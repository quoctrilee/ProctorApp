//! Prepare pinned x64 SDKs before tauri-build copies the runtime files.
//! Only build machines need network access. Cached archives also work offline.
use sha2::{Digest, Sha256};
use std::{error::Error, fs, io, path::Path, process::Command};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn sdk(root: &Path, name: &str, url: &str, sha256: &str, files: &[&str]) -> Result<()> {
    let ready = root.join(format!("{name}.ready"));
    if fs::read_to_string(&ready).as_deref().ok() == Some(sha256)
        && files.iter().all(|f| root.join(f).exists())
    {
        return Ok(());
    }
    let archive = root.join(name);
    let download = !archive.exists();
    let path = if download {
        archive.with_extension("part")
    } else {
        archive.clone()
    };
    if download
        && !Command::new("curl.exe")
            .args([
                "--fail",
                "--location",
                "--retry",
                "2",
                "--silent",
                "--show-error",
                "--output",
            ])
            .arg(&path)
            .arg(url)
            .status()?
            .success()
    {
        return Err(format!("Download {url} to {}", archive.display()).into());
    }
    let mut digest = Sha256::new();
    io::copy(&mut fs::File::open(&path)?, &mut digest)?;
    if format!("{:x}", digest.finalize()) != sha256 {
        return Err(format!("Unexpected SHA-256 for {}", path.display()).into());
    }
    if download {
        fs::rename(path, &archive)?;
    }
    if !Command::new("tar.exe")
        .current_dir(root)
        .args(["-xf", name])
        .args(files)
        .status()?
        .success()
    {
        return Err(format!("Failed to extract {name} with Windows tar").into());
    }
    fs::write(ready, sha256)?;
    Ok(())
}

// Bundle the app-local Microsoft runtime from the installed MSVC redistributables.
// A clean machine may have WebView2 without the C++ runtime used by both DLLs.
fn copy_crt(root: &Path, compiler: &Path) -> Result<()> {
    let vc = compiler
        .ancestors()
        .find(|p| p.ends_with("VC"))
        .ok_or("MSVC installation not found")?;
    let mut dirs = fs::read_dir(vc.join("Redist/MSVC"))?
        .filter_map(|v| v.ok())
        .map(|v| v.path().join("x64"))
        .collect::<Vec<_>>();
    dirs.sort();
    let crt = dirs
        .iter()
        .rev()
        .filter_map(|p| fs::read_dir(p).ok())
        .flatten()
        .filter_map(|v| v.ok())
        .map(|d| d.path())
        .find(|p| p.join("msvcp140_1.dll").is_file())
        .ok_or("Install the MSVC x64 redistributable files with Visual Studio Build Tools")?;
    let dest = root.join("crt");
    fs::create_dir_all(&dest)?;
    for file in [
        "concrt140.dll",
        "msvcp140.dll",
        "msvcp140_1.dll",
        "vcruntime140.dll",
        "vcruntime140_1.dll",
    ] {
        let from = crt.join(file);
        let to = dest.join(file);
        if !to.exists() || fs::read(&to)? != fs::read(&from)? {
            fs::copy(&from, to)?;
        }
        println!("cargo:rerun-if-changed={}", from.display());
    }
    Ok(())
}

pub fn prepare() -> Result<()> {
    let root = Path::new("target/webcam-sdk");
    fs::create_dir_all(root)?;
    sdk(
        root,
        "opencv-4.12.0.exe",
        "https://github.com/opencv/opencv/releases/download/4.12.0/opencv-4.12.0-windows.exe",
        "b753b14d880b9bc8d89d6acd3b665c040baec0211078435432fcae117db707af",
        &[
            "opencv/build/include",
            "opencv/build/LICENSE",
            "opencv/build/etc/licenses",
            "opencv/build/x64/vc16/bin/opencv_world4120.dll",
            "opencv/build/x64/vc16/lib/opencv_world4120.lib",
        ],
    )?;
    sdk(root, "ort-1.23.2.zip",
        "https://github.com/microsoft/onnxruntime/releases/download/v1.23.2/onnxruntime-win-x64-1.23.2.zip",
        "0b38df9af21834e41e73d602d90db5cb06dbd1ca618948b8f1d66d607ac9f3cd",
        &["onnxruntime-win-x64-1.23.2/lib/onnxruntime.dll",
          "onnxruntime-win-x64-1.23.2/lib/onnxruntime_providers_shared.dll",
          "onnxruntime-win-x64-1.23.2/LICENSE", "onnxruntime-win-x64-1.23.2/ThirdPartyNotices.txt"])?;
    println!("cargo:rerun-if-changed=native/vision.cpp");
    let cv = std::env::current_dir()?.join(root).join("opencv/build");
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++17")
        .flag("/EHsc")
        .flag("/external:W0")
        .flag("/external:anglebrackets")
        .include(cv.join("include"))
        .file("native/vision.cpp");
    copy_crt(root, build.get_compiler().path())?;
    build.compile("vision");
    println!(
        "cargo:rustc-link-search=native={}",
        cv.join("x64/vc16/lib").display()
    );
    println!("cargo:rustc-link-lib=dylib=opencv_world4120");
    Ok(())
}
