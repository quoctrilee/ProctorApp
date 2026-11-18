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
}

impl LockdownManager {
    pub fn new(dev_mode: bool) -> Self {
        Self {
            engaged: Arc::new(AtomicBool::new(false)),
            dev_mode,
            #[cfg(target_os = "windows")]
            guard_stop: None,
        }
    }

    /// Engage all lockdown features.
    #[cfg(target_os = "windows")]
    pub fn engage(&mut self, hwnd: HWND) {
        if self.engaged.swap(true, Ordering::AcqRel) {
            return; // already engaged
        }

        if self.dev_mode {
            tracing::warn!("Dev mode: lockdown engage() called but all features are DISABLED");
            return;
        }

        // Apply kiosk window settings
        kiosk::apply_kiosk(hwnd);

        // Start foreground guard
        let stop = Arc::new(AtomicBool::new(false));
        self.guard_stop = Some(stop.clone());
        foreground_guard::start_foreground_guard(hwnd, stop);

        // Install keyboard hook
        keyboard_hook::install_hook(self.dev_mode);

        tracing::info!("Lockdown engaged");
    }

    /// Disengage all lockdown features.
    #[cfg(target_os = "windows")]
    pub fn disengage(&mut self) {
        if !self.engaged.swap(false, Ordering::AcqRel) {
            return; // not engaged
        }

        if self.dev_mode {
            return;
        }

        // Stop foreground guard
        if let Some(stop) = self.guard_stop.take() {
            stop.store(true, Ordering::Release);
        }

        // Uninstall keyboard hook
        keyboard_hook::uninstall_hook();

        tracing::info!("Lockdown disengaged");
    }

    pub fn is_engaged(&self) -> bool {
        self.engaged.load(Ordering::Acquire)
    }
}
