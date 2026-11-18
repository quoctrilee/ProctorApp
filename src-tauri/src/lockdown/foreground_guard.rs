// Foreground guard: keeps the exam window in front every 500ms
// In dev mode: skip entirely

use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::HWND;
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;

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
            let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
            // SAFETY: HWND is a raw pointer; we keep it alive via the app window handle
            unsafe {
                let _ = SetForegroundWindow(hwnd);
            }
        }
        tracing::debug!("ForegroundGuard stopped");
    });
}

#[cfg(not(target_os = "windows"))]
pub fn start_foreground_guard(_stop: Arc<AtomicBool>) {}
