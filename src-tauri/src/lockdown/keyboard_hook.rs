// WH_KEYBOARD_LL low-level keyboard hook
// Blocks system shortcuts (Win, Alt+Tab, Alt+F4, PrintScreen, etc.)
// In dev mode: install hook but log instead of blocking
// Auto-unhooks after 10s if no heartbeat received

use std::sync::{
    atomic::{AtomicBool, AtomicI64, Ordering},
    Arc, OnceLock,
};

#[cfg(target_os = "windows")]
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
#[cfg(target_os = "windows")]
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, SetWindowsHookExW, UnhookWindowsHookEx,
    HHOOK, KBDLLHOOKSTRUCT, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN,
};
#[cfg(target_os = "windows")]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_LWIN, VK_RWIN, VK_TAB, VK_F4, VK_ESCAPE, VK_SNAPSHOT,
};

/// Global hook handle (set/cleared on hook thread)
static HOOK_HANDLE: OnceLock<std::sync::Mutex<Option<isize>>> = OnceLock::new();
/// Dev mode flag for the hook callback
static DEV_MODE_HOOK: AtomicBool = AtomicBool::new(false);
/// Last heartbeat timestamp (ms). Watchdog checks this.
static LAST_HEARTBEAT_MS: AtomicI64 = AtomicI64::new(0);
/// Whether the hook is installed
static HOOK_INSTALLED: AtomicBool = AtomicBool::new(false);

/// Send a heartbeat to prevent the watchdog from unhooking
pub fn heartbeat() {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    LAST_HEARTBEAT_MS.store(now, Ordering::Release);
}

/// Install the low-level keyboard hook.
/// Spawns a dedicated message-loop thread for the hook.
pub fn install_hook(dev_mode: bool) {
    if HOOK_INSTALLED.swap(true, Ordering::AcqRel) {
        return; // already installed
    }

    DEV_MODE_HOOK.store(dev_mode, Ordering::Release);
    heartbeat(); // initial heartbeat

    // Start watchdog
    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = stop.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(2));
        loop {
            interval.tick().await;
            if stop_clone.load(Ordering::Acquire) {
                break;
            }
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64;
            let last = LAST_HEARTBEAT_MS.load(Ordering::Acquire);
            if last > 0 && (now - last) > 10_000 {
                tracing::warn!("Keyboard hook watchdog: no heartbeat in 10s, unhooking");
                uninstall_hook();
                break;
            }
        }
    });

    #[cfg(target_os = "windows")]
    std::thread::spawn(move || {
        hook_thread_main();
        stop.store(true, Ordering::Release);
    });
}

/// Uninstall the keyboard hook
pub fn uninstall_hook() {
    if !HOOK_INSTALLED.swap(false, Ordering::AcqRel) {
        return;
    }

    #[cfg(target_os = "windows")]
    {
        let guard = HOOK_HANDLE
            .get_or_init(|| std::sync::Mutex::new(None))
            .lock();
        if let Ok(mut h) = guard {
            if let Some(raw) = h.take() {
                // SAFETY: HHOOK from raw isize is valid if we stored it correctly
                let hhook = HHOOK(raw as *mut std::ffi::c_void);
                unsafe { let _ = UnhookWindowsHookEx(hhook); }
                tracing::info!("Keyboard hook uninstalled");
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn hook_thread_main() {
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, TranslateMessage, DispatchMessageW, MSG};

    // SAFETY: GetModuleHandleW(None) returns the exe module handle, always valid
    let hmod = unsafe { GetModuleHandleW(None) }.unwrap_or_default();

    // SAFETY: SetWindowsHookExW installs a system-wide hook; callback is a valid extern fn
    let hhook = unsafe {
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), hmod, 0)
    };

    match hhook {
        Ok(h) => {
            let raw = h.0 as isize;
            let storage = HOOK_HANDLE.get_or_init(|| std::sync::Mutex::new(None));
            if let Ok(mut guard) = storage.lock() {
                *guard = Some(raw);
            }
            tracing::info!("Keyboard hook installed (dev_mode={})", DEV_MODE_HOOK.load(Ordering::Acquire));
        }
        Err(e) => {
            tracing::error!("SetWindowsHookExW failed: {}", e);
            HOOK_INSTALLED.store(false, Ordering::Release);
            return;
        }
    }

    // Run message loop (required for LL hook)
    let mut msg = MSG::default();
    loop {
        // SAFETY: GetMessageW is safe to call in a message loop
        let ret = unsafe { GetMessageW(&mut msg, HWND::default(), 0, 0) };
        if ret.0 <= 0 {
            break;
        }
        // SAFETY: TranslateMessage and DispatchMessageW are safe with valid MSG
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !HOOK_INSTALLED.load(Ordering::Acquire) {
            break;
        }
    }
}

#[cfg(target_os = "windows")]
unsafe extern "system" fn keyboard_proc(ncode: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if ncode < 0 {
        return CallNextHookEx(HHOOK::default(), ncode, wparam, lparam);
    }

    let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
    let vk = kb.vkCode;
    let flags = kb.flags.0; // convert KBDLLHOOKSTRUCT_FLAGS to u32
    let is_key_down = wparam.0 as u32 == WM_KEYDOWN || wparam.0 as u32 == WM_SYSKEYDOWN;

    if !is_key_down {
        return CallNextHookEx(HHOOK::default(), ncode, wparam, lparam);
    }

    let blocked = should_block(vk, flags);
    let dev_mode = DEV_MODE_HOOK.load(Ordering::Relaxed);

    if blocked {
        if dev_mode {
            tracing::debug!("KB hook [DEV]: would block vk=0x{:X} flags=0x{:X}", vk, flags);
        } else {
            tracing::debug!("KB hook: blocking vk=0x{:X} flags=0x{:X}", vk, flags);
            return LRESULT(1); // block
        }
    }

    CallNextHookEx(HHOOK::default(), ncode, wparam, lparam)
}

#[cfg(target_os = "windows")]
fn should_block(vk: u32, flags: u32) -> bool {
    const LLKHF_ALTDOWN: u32 = 0x20;
    let alt_down = (flags & LLKHF_ALTDOWN) != 0;

    match vk {
        // Win keys
        v if v == VK_LWIN.0 as u32 || v == VK_RWIN.0 as u32 => true,
        // Alt+Tab, Alt+Shift+Tab
        v if (v == VK_TAB.0 as u32) && alt_down => true,
        // Alt+F4
        v if (v == VK_F4.0 as u32) && alt_down => true,
        // Alt+Esc
        v if (v == VK_ESCAPE.0 as u32) && alt_down => true,
        // PrintScreen
        v if v == VK_SNAPSHOT.0 as u32 => true,
        _ => false,
    }
}
