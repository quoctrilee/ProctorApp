// Kiosk window management: apply/remove fullscreen HWND_TOPMOST settings
// In dev mode: skip entirely

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::HWND;
#[cfg(target_os = "windows")]
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
};

/// Apply kiosk mode: HWND_TOPMOST covering the full monitor bounds (including taskbar)
#[cfg(target_os = "windows")]
pub fn apply_kiosk(hwnd: HWND) {
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };

    // SAFETY: MonitorFromWindow and GetMonitorInfoW are safe with a valid HWND and properly sized MONITORINFO.
    let (x, y, w, h) = unsafe {
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let rc = mi.rcMonitor;
            (rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top)
        } else {
            (0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))
        }
    };

    // SAFETY: SetWindowPos is safe to call with valid HWND and full monitor coordinates.
    let result = unsafe {
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            w,
            h,
            SWP_SHOWWINDOW | SWP_FRAMECHANGED,
        )
    };

    if let Err(e) = result {
        tracing::error!("apply_kiosk SetWindowPos failed: {}", e);
    } else {
        tracing::info!(x, y, w, h, "Kiosk mode applied");
    }
}

/// Remove kiosk mode — drop HWND_TOPMOST without re-showing or resizing
#[cfg(target_os = "windows")]
pub fn remove_kiosk(hwnd: HWND) {
    // SAFETY: SetWindowPos is safe to call with valid HWND
    let result = unsafe {
        SetWindowPos(
            hwnd,
            HWND_NOTOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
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
