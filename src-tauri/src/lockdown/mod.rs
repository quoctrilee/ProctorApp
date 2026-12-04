// Lockdown features: keyboard hook, kiosk, foreground guard, shortcuts
// All features respect dev_mode: when true, log only — never block or restrict

pub mod foreground_guard;
pub mod keyboard_hook;
pub mod kiosk;
pub mod shortcuts;

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::HWND;

use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

pub struct LockdownManager {
    engaged: Arc<AtomicBool>,
    dev_mode: bool,
    #[cfg(target_os = "windows")]
    guard_stop: Option<Arc<AtomicBool>>,
    /// Stored HWND (as Send-safe isize) so we can remove kiosk on disengage
    #[cfg(target_os = "windows")]
    kiosk_hwnd_raw: Option<isize>,
}

impl LockdownManager {
    pub fn new(dev_mode: bool) -> Self {
        Self {
            engaged: Arc::new(AtomicBool::new(false)),
            dev_mode,
            #[cfg(target_os = "windows")]
            guard_stop: None,
            #[cfg(target_os = "windows")]
            kiosk_hwnd_raw: None,
        }
    }

    /// Engage all lockdown features using a Send-safe raw HWND value.
    #[cfg(target_os = "windows")]
    pub fn engage(&mut self, hwnd_raw: isize) {
        if self.engaged.swap(true, Ordering::AcqRel) {
            return; // already engaged
        }

        if self.dev_mode {
            tracing::warn!("Dev mode: lockdown engage() called but all features are DISABLED");
            return;
        }

        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);

        // Apply kiosk window settings
        kiosk::apply_kiosk(hwnd);
        self.kiosk_hwnd_raw = Some(hwnd_raw);

        // Start foreground guard
        let stop = Arc::new(AtomicBool::new(false));
        self.guard_stop = Some(stop.clone());
        foreground_guard::start_foreground_guard(hwnd, stop);

        // Install keyboard hook
        keyboard_hook::install_hook(self.dev_mode);

        tracing::info!("Lockdown engaged");
    }

    /// Disengage all lockdown features.
    /// MUST be called before closing exam windows so the user is never trapped.
    pub fn disengage(&mut self) {
        if !self.engaged.swap(false, Ordering::AcqRel) {
            return; // not engaged
        }

        if self.dev_mode {
            return;
        }

        #[cfg(target_os = "windows")]
        {
            // Stop foreground guard
            if let Some(stop) = self.guard_stop.take() {
                stop.store(true, Ordering::Release);
            }

            // Remove kiosk (HWND_TOPMOST -> HWND_NOTOPMOST)
            if let Some(raw) = self.kiosk_hwnd_raw.take() {
                let hwnd = HWND(raw as *mut std::ffi::c_void);
                kiosk::remove_kiosk(hwnd);
            }

            // Uninstall keyboard hook
            keyboard_hook::uninstall_hook();
        }

        tracing::info!("Lockdown disengaged");
    }

    pub fn is_engaged(&self) -> bool {
        self.engaged.load(Ordering::Acquire)
    }
}
