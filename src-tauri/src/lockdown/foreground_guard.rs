// Foreground guard: keeps the exam window in front every 500ms
// In dev mode: skip entirely

use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::HWND;
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetForegroundWindow, SetForegroundWindow, GA_ROOT,
};

/// Start the foreground guard loop in a tokio task.
/// Stops when `stop` AtomicBool is set to true.
#[cfg(target_os = "windows")]
pub fn start_foreground_guard(hwnd: HWND, stop: Arc<AtomicBool>) {
    // HWND is not Send, so we capture the raw value
    let hwnd_raw = hwnd.0 as isize;

    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_millis(500));
        loop {
            interval.tick().await;
            if stop.load(Ordering::Acquire) {
                break;
            }
            let target = HWND(hwnd_raw as *mut std::ffi::c_void);
            // SAFETY: target HWND is kept alive while exam window is open; GetForegroundWindow/GetAncestor
            // safely inspect the current foreground window so we don't steal focus from child WebView2 panes.
            unsafe {
                let fg = GetForegroundWindow();
                let root = if fg.0.is_null() { HWND::default() } else { GetAncestor(fg, GA_ROOT) };
                if fg != target && root != target {
                    let _ = SetForegroundWindow(target);
                }
            }
        }
        tracing::debug!("ForegroundGuard stopped");
    });
}

#[cfg(not(target_os = "windows"))]
pub fn start_foreground_guard(_stop: Arc<AtomicBool>) {}
