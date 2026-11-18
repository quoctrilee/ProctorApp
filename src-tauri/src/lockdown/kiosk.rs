// Kiosk window management: apply/remove fullscreen HWND_TOPMOST settings
// In dev mode: skip entirely

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::HWND;
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SetWindowPos, SM_CXSCREEN, SM_CYSCREEN,
    SWP_FRAMECHANGED, SWP_SHOWWINDOW, HWND_TOPMOST,
};

/// Apply kiosk mode: HWND_TOPMOST + fullscreen
#[cfg(target_os = "windows")]
pub fn apply_kiosk(hwnd: HWND) {
    let w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let h = unsafe { GetSystemMetrics(SM_CYSCREEN) };

    // SAFETY: SetWindowPos is safe to call with valid HWND and correct parameters
    let result = unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0, 0, w, h,
            SWP_SHOWWINDOW | SWP_FRAMECHANGED,
        )
    };

    if let Err(e) = result {
        tracing::error!("apply_kiosk SetWindowPos failed: {}", e);
    } else {
        tracing::info!("Kiosk mode applied: {}x{}", w, h);
    }
}

/// Remove kiosk mode — restore normal window
#[cfg(target_os = "windows")]
pub fn remove_kiosk(hwnd: HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{HWND_NOTOPMOST, SWP_NOMOVE, SWP_NOSIZE};

    // SAFETY: SetWindowPos is safe to call with valid HWND
    let result = unsafe {
        SetWindowPos(
            hwnd,
            HWND_NOTOPMOST,
            100, 100, 1280, 800,
            SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE,
        )
    };

    if let Err(e) = result {
        tracing::error!("remove_kiosk SetWindowPos failed: {}", e);
    }
}

#[cfg(not(target_os = "windows"))]
pub fn apply_kiosk() {}
#[cfg(not(target_os = "windows"))]
pub fn remove_kiosk() {}
