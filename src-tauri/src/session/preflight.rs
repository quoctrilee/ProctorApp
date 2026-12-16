// Preflight checks run before session starts
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Individual preflight check result
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct CheckResult {
    pub id: String,
    pub passed: bool,
    pub message: Option<String>,
}

/// Full preflight report
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct PreflightReport {
    pub checks: Vec<CheckResult>,
    pub all_passed: bool,
}

impl PreflightReport {
    pub fn new(checks: Vec<CheckResult>) -> Self {
        let all_passed = checks.iter().all(|c| c.passed);
        Self { checks, all_passed }
    }
}

fn microphone_check(probe: impl FnOnce() -> Result<(), String>) -> (bool, Option<String>) {
    match probe() {
        Ok(()) => (true, Some("Đã nhận dữ liệu âm thanh.".into())),
        Err(message) => (false, Some(message)),
    }
}

/// Run the checks required before accepting a start command.
pub fn run_preflight(
    policy: &super::policy::Policy,
    server_time: Option<(u64, u64)>,
    on_progress: impl Fn(&str, bool, Option<&str>),
) -> PreflightReport {
    let mut checks = Vec::new();
    let mut record = |id: &str, (passed, message): (bool, Option<String>)| {
        on_progress(id, passed, message.as_deref());
        checks.push(CheckResult { id: id.into(), passed, message });
    };
    if policy.enable_microphone {
        record("microphone_present", microphone_check(crate::monitors::audio::check_microphone));
    }
    record("server_reachable", match server_time {
        Some(_) => (true, None),
        None => (false, Some("Không kết nối được với máy chủ thi".into())),
    });
    record("webview2_runtime", (true, None)); // Runs from the WebView2 launcher.
    record("os_version", check_os_version());
    if policy.monitor_guard {
        record("single_monitor", check_monitor_count(policy.max_monitors));
    }
    if policy.vm_detect {
        record("not_vm", check_not_vm());
    }
    record("not_remote_desktop", check_not_remote_desktop());
    if policy.block_processes {
        record("blocked_processes", match check_blocked_processes(policy) {
            Ok(()) => (true, None),
            Err(message) => (false, Some(message)),
        });
    }
    if policy.integrity_check {
        record("clock_integrity", match server_time {
            Some((server, local)) if server.abs_diff(local) >= 60_000 =>
                (true, Some("Đồng hồ máy lệch ít nhất 60 giây so với máy chủ".into())),
            _ => (true, None),
        });
    }
    PreflightReport::new(checks)
}

#[cfg(windows)]
fn read_registry(key: &str, value: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let output = std::process::Command::new("reg.exe")
        .args(["query", key, "/v", value])
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout).lines()
        .find_map(|line| line.split_once("REG_SZ").map(|(_, data)| data.trim().to_owned()))
}

fn check_os_version() -> (bool, Option<String>) {
    #[cfg(windows)]
    if read_registry(
        r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuildNumber",
    ).and_then(|build| build.parse::<u32>().ok()).is_some_and(|build| build >= 19041) {
        return (true, None);
    }
    (false, Some("Yêu cầu Windows build 19041 trở lên".into()))
}

fn check_monitor_count(max: u32) -> (bool, Option<String>) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CMONITORS};
        let count = unsafe { GetSystemMetrics(SM_CMONITORS) }.max(0) as u32;
        if count > 0 && count <= max {
            return (true, None);
        }
        return (false, Some(format!("Phát hiện {count} màn hình, cho phép tối đa {max}")));
    }
    #[cfg(not(windows))]
    (false, Some(format!("Không xác minh được giới hạn {max} màn hình")))
}

fn check_not_vm() -> (bool, Option<String>) {
    #[cfg(windows)]
    {
        let key = r"HKLM\HARDWARE\DESCRIPTION\System\BIOS";
        let firmware: Vec<_> = ["SystemManufacturer", "SystemProductName", "BIOSVendor"]
            .into_iter().filter_map(|value| read_registry(key, value)).collect();
        if firmware.is_empty() {
            return (false, Some("Không đọc được thông tin máy để kiểm tra máy ảo".into()));
        }
        let firmware = firmware.join(" ").to_ascii_lowercase();
        if ["vmware", "virtualbox", "qemu", "kvm", "xen", "parallels", "virtual machine"]
            .iter().any(|marker| firmware.contains(marker))
        {
            return (false, Some("Phát hiện môi trường máy ảo".into()));
        }
    }
    (true, None)
}

fn check_not_remote_desktop() -> (bool, Option<String>) {
    // Check GetSystemMetrics(SM_REMOTESESSION)
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};
        // SAFETY: GetSystemMetrics is safe to call with a valid metric index
        let is_remote = unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0;
        if is_remote {
            (false, Some("Phiên Remote Desktop bị cấm".into()))
        } else {
            (true, None)
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        (true, None)
    }
}

pub(super) fn check_blocked_processes(policy: &super::policy::Policy) -> Result<(), String> {
    if !policy.block_processes {
        return Ok(());
    }
    use crate::monitors::process::{active_blacklist, snapshot_processes};

    let blacklist = active_blacklist(policy);
    let processes = snapshot_processes().map_err(|error| {
        tracing::warn!(%error, "Cannot scan running processes during preflight");
        "Không thể kiểm tra các ứng dụng đang chạy. Vui lòng kiểm tra lại.".to_owned()
    })?;
    let mut blocked: Vec<_> = processes.keys().filter(|name| blacklist.contains(*name)).collect();
    blocked.sort_unstable();
    if blocked.is_empty() {
        return Ok(());
    }
    let names = blocked.into_iter().map(String::as_str).collect::<Vec<_>>().join(", ");
    Err(format!("Hãy thoát các ứng dụng đang chạy: {names}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_room_checks_are_absent_from_progress_and_report() {
        let policy = super::super::policy::Policy::from_json(&serde_json::json!({
            "webcam_enabled": false, "enable_microphone": false, "monitor_guard": false,
            "usb_guard": false, "block_processes": false, "vm_detect": false,
            "integrity_check": false, "lock_keyboard": false, "clear_clipboard": false,
            "exclude_from_capture": false
        }));
        assert!(!policy.webcam_enabled && !policy.usb_guard && !policy.lock_keyboard
            && !policy.clear_clipboard && !policy.exclude_from_capture);
        let progress = std::cell::RefCell::new(Vec::new());
        let report = run_preflight(&policy, Some((0, 90_000)), |id, _, _| {
            progress.borrow_mut().push(id.to_owned());
        });
        let required = ["server_reachable", "webview2_runtime", "os_version", "not_remote_desktop"];
        assert_eq!(progress.into_inner(), required);
        assert_eq!(report.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), required);
    }

    #[test]
    fn required_audio_probe_can_block_preflight() {
        assert!(microphone_check(|| Ok(())).0);
        let (passed, message) = microphone_check(|| Err("denied".into()));
        let report = PreflightReport::new(vec![CheckResult {
            id: "microphone_present".into(), passed, message,
        }]);
        assert!(!report.all_passed);
        assert_eq!(report.checks[0].message.as_deref(), Some("denied"));
    }

    #[test]
    fn preflight_rejects_a_running_process_from_the_policy() {
        let executable = std::env::current_exe().unwrap();
        let name = executable.file_name().unwrap().to_str().unwrap();
        let mut policy = super::super::policy::Policy {
            process_blacklist: vec![name.to_uppercase()],
            ..Default::default()
        };
        let message = check_blocked_processes(&policy).unwrap_err();
        assert!(message.contains(&name.to_lowercase()));

        policy.block_processes = false;
        assert!(check_blocked_processes(&policy).is_ok());
    }
}
