// WH_KEYBOARD_LL low-level keyboard hook
// Blocks system shortcuts (Win, Alt+Tab, Alt+F4, PrintScreen, etc.)
// In dev mode: install hook but log instead of blocking
// Auto-unhooks after 10s if no heartbeat received

use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(windows)]
use std::sync::{Arc, Mutex};

#[cfg(windows)]
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, SetWindowsHookExW, UnhookWindowsHookEx,
    HHOOK, KBDLLHOOKSTRUCT, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_LWIN, VK_RWIN, VK_TAB, VK_F4, VK_ESCAPE, VK_SNAPSHOT,
    VK_F11, VK_F12, VK_LCONTROL, VK_RCONTROL, VK_LSHIFT, VK_RSHIFT,
};

#[cfg(windows)]
struct HookThread {
    id: u32,
    thread: std::thread::JoinHandle<()>,
    last_heartbeat: Arc<Mutex<std::time::Instant>>,
}

#[cfg(windows)]
static HOOK: Mutex<Option<HookThread>> = Mutex::new(None);
static DEV_MODE_HOOK: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
pub fn install_hook(dev_mode: bool, block_print_screen: bool, app: tauri::AppHandle, events: crate::monitors::EventSender) -> bool {
    let mut hook = HOOK.lock().unwrap();
    if hook.is_some() {
        return true;
    }

    DEV_MODE_HOOK.store(dev_mode, Ordering::Relaxed);

    let (ready, started) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || hook_thread_main(ready, events, block_print_screen));
    let Ok(Some(id)) = started.recv_timeout(std::time::Duration::from_secs(2)) else {
        return false;
    };

    let last_heartbeat = Arc::new(Mutex::new(std::time::Instant::now()));
    *hook = Some(HookThread { id, thread, last_heartbeat: last_heartbeat.clone() });
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(2));
        loop {
            interval.tick().await;
            let mut hook = HOOK.lock().unwrap();
            if !hook.as_ref().is_some_and(|running| Arc::ptr_eq(&running.last_heartbeat, &last_heartbeat)) {
                break;
            }
            if last_heartbeat.lock().unwrap().elapsed() > std::time::Duration::from_secs(10) {
                tracing::warn!("Keyboard hook watchdog timed out");
                if let Some(running) = hook.take() {
                    stop_thread(running);
                }
                break;
            }
            let heartbeat = last_heartbeat.clone();
            let _ = app.run_on_main_thread(move || {
                *heartbeat.lock().unwrap() = std::time::Instant::now();
            });
        }
    });
    true
}

pub fn uninstall_hook() {
    #[cfg(windows)]
    if let Some(running) = HOOK.lock().unwrap().take() {
        stop_thread(running);
    }
}

#[cfg(windows)]
fn stop_thread(running: HookThread) {
    use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
    let posted = unsafe { PostThreadMessageW(running.id, WM_QUIT, WPARAM(0), LPARAM(0)) };
    if posted.is_ok() || running.thread.is_finished() {
        let _ = running.thread.join();
    }
}

#[cfg(windows)]
fn hook_thread_main(ready: std::sync::mpsc::Sender<Option<u32>>, events: crate::monitors::EventSender, block_print_screen: bool) {
    use windows::Win32::System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, PeekMessageW, TranslateMessage, DispatchMessageW, MSG, PM_NOREMOVE,
    };

    KEYS.with(|keys| {
        let mut keys = keys.borrow_mut();
        keys.events = Some(events);
        keys.block_print_screen = block_print_screen;
    });
    let mut message = MSG::default();
    // Initialize the thread message queue before sharing its ID.
    unsafe { let _ = PeekMessageW(&mut message, HWND::default(), 0, 0, PM_NOREMOVE); }
    let module = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
    let hook = match unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0) } {
        Ok(hook) => hook,
        Err(error) => {
            tracing::error!(%error, "Cannot install exam keyboard hook");
            let _ = ready.send(None);
            return;
        }
    };
    if ready.send(Some(unsafe { GetCurrentThreadId() })).is_ok() {
        unsafe {
            while GetMessageW(&mut message, HWND::default(), 0, 0).0 > 0 {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
    unsafe { let _ = UnhookWindowsHookEx(hook); }
}

#[cfg(windows)]
struct KeyState {
    pressed: [bool; 256],
    blocked: [bool; 256],
    standalone_win: bool,
    block_print_screen: bool,
    events: Option<crate::monitors::EventSender>,
}

#[cfg(windows)]
thread_local! {
    static KEYS: std::cell::RefCell<KeyState> = const { std::cell::RefCell::new(KeyState {
        pressed: [false; 256],
        blocked: [false; 256],
        standalone_win: false,
        block_print_screen: true,
        events: None,
    }) };
}

#[cfg(windows)]
unsafe extern "system" fn keyboard_proc(ncode: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if ncode >= 0 {
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let vk = kb.vkCode as usize;
        if vk < 256 {
            let blocked = KEYS.with(|keys| {
                let mut keys = keys.borrow_mut();
                match wparam.0 as u32 {
                    WM_KEYDOWN | WM_SYSKEYDOWN => {
                        let first_press = !std::mem::replace(&mut keys.pressed[vk], true);
                        // An allowed Win+PrintScreen must not be counted as a standalone Win press.
                        if vk == VK_SNAPSHOT.0 as usize && !keys.block_print_screen {
                            keys.standalone_win = false;
                        }
                        if let Some(combo) = keys.blocked_combo(vk, kb.flags.0) {
                            if DEV_MODE_HOOK.load(Ordering::Relaxed) {
                                if first_press {
                                    tracing::debug!(combo, "KB hook [DEV]: would block shortcut");
                                }
                            } else {
                                if !keys.blocked[vk] {
                                    match combo {
                                        "Win" => keys.standalone_win = true,
                                        "Win+PrintScreen" => {
                                            keys.standalone_win = false;
                                            keys.report(combo);
                                        }
                                        _ => keys.report(combo),
                                    }
                                }
                                keys.blocked[vk] = true;
                            }
                        }
                        keys.blocked[vk]
                    }
                    WM_KEYUP | WM_SYSKEYUP => {
                        keys.pressed[vk] = false;
                        let blocked = std::mem::take(&mut keys.blocked[vk]);
                        if blocked && (vk == VK_LWIN.0 as usize || vk == VK_RWIN.0 as usize)
                            && !keys.win_pressed() && std::mem::take(&mut keys.standalone_win)
                        {
                            keys.report("Win");
                        }
                        blocked
                    }
                    _ => false,
                }
            });
            if blocked {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(HHOOK::default(), ncode, wparam, lparam)
}

#[cfg(windows)]
impl KeyState {
    fn win_pressed(&self) -> bool {
        self.pressed[VK_LWIN.0 as usize] || self.pressed[VK_RWIN.0 as usize]
    }

    fn blocked_combo(&self, vk: usize, flags: u32) -> Option<&'static str> {
        let alt = flags & 0x20 != 0; // LLKHF_ALTDOWN
        let ctrl = self.pressed[VK_LCONTROL.0 as usize] || self.pressed[VK_RCONTROL.0 as usize];
        let shift = self.pressed[VK_LSHIFT.0 as usize] || self.pressed[VK_RSHIFT.0 as usize];
        let win = self.win_pressed();

        match vk as u16 {
            v if v == VK_LWIN.0 || v == VK_RWIN.0 => Some("Win"),
            v if v == VK_TAB.0 && alt && shift => Some("Alt+Shift+Tab"),
            v if v == VK_TAB.0 && alt => Some("Alt+Tab"),
            v if v == VK_F4.0 && alt => Some("Alt+F4"),
            v if v == VK_ESCAPE.0 && ctrl && shift => Some("Ctrl+Shift+Esc"),
            v if v == VK_ESCAPE.0 && alt => Some("Alt+Esc"),
            v if v == VK_ESCAPE.0 && ctrl => Some("Ctrl+Esc"),
            v if v == VK_SNAPSHOT.0 && !self.block_print_screen => None,
            v if v == VK_SNAPSHOT.0 && win => Some("Win+PrintScreen"),
            v if v == VK_SNAPSHOT.0 && alt => Some("Alt+PrintScreen"),
            v if v == VK_SNAPSHOT.0 => Some("PrintScreen"),
            v if v == VK_F11.0 => Some("F11"),
            v if v == VK_F12.0 => Some("F12"),
            _ => None,
        }
    }

    fn report(&self, combo: &'static str) {
        use crate::events::model::{EventSource, RawEvent, Severity};

        if let Some(events) = &self.events {
            let _ = events.try_send(RawEvent::new(
                "SHORTCUT_BLOCKED",
                EventSource::Os,
                Severity::Warning,
                serde_json::json!({ "combo": combo }),
                None,
            ));
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn capture_off_allows_print_screen_without_disabling_other_shortcuts() {
        KEYS.with(|keys| {
            let mut keys = keys.borrow_mut();
            keys.block_print_screen = false;
            assert_eq!(keys.blocked_combo(VK_SNAPSHOT.0 as usize, 0), None);
            assert_eq!(keys.blocked_combo(VK_SNAPSHOT.0 as usize, 0x20), None);
            keys.pressed[VK_LWIN.0 as usize] = true;
            assert_eq!(keys.blocked_combo(VK_SNAPSHOT.0 as usize, 0), None);
            keys.pressed[VK_LWIN.0 as usize] = false;
            assert_eq!(keys.blocked_combo(VK_TAB.0 as usize, 0x20), Some("Alt+Tab"));
            keys.block_print_screen = true;
            assert_eq!(keys.blocked_combo(VK_SNAPSHOT.0 as usize, 0x20), Some("Alt+PrintScreen"));
        });
    }

    #[test]
    fn held_windows_print_screen_reports_once_per_press() {
        let (events, mut received) = tokio::sync::mpsc::channel(8);
        KEYS.with(|keys| keys.borrow_mut().events = Some(events));

        let key = |vk: u16, message: u32| {
            let data = KBDLLHOOKSTRUCT { vkCode: u32::from(vk), ..Default::default() };
            let result = unsafe {
                keyboard_proc(0, WPARAM(message as usize), LPARAM(&data as *const _ as isize))
            };
            assert_eq!(result.0, 1);
        };

        key(VK_LWIN.0, WM_KEYDOWN);
        for _ in 0..2 {
            for _ in 0..3 {
                key(VK_SNAPSHOT.0, WM_KEYDOWN);
            }
            key(VK_SNAPSHOT.0, WM_KEYUP);
            assert_eq!(received.try_recv().unwrap().payload["combo"], "Win+PrintScreen");
            assert!(received.try_recv().is_err());
        }
        key(VK_LWIN.0, WM_KEYUP);
        assert!(received.try_recv().is_err());
    }
}
