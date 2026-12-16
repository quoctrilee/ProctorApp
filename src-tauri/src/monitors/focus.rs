// Focus Monitor: tracks foreground window changes using SetWinEventHook for EVENT_SYSTEM_FOREGROUND.
// When non-whitelisted app gets focus, emits `app.focus.lost` event.
// In dev mode: logs only, does not emit event.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, GetWindowTextW, GetWindowThreadProcessId,
    PostThreadMessageW, TranslateMessage, EVENT_SYSTEM_FOREGROUND, MSG, WM_QUIT,
};

use crate::events::model::{EventSource, RawEvent, Severity};
use crate::events::pipeline::now_ms;
use crate::monitors::{EventSender, Monitor, MonitorCtx, MonitorError};

pub const WINEVENT_OUTOFCONTEXT: u32 = 0;

struct FocusHookContext {
    bus: EventSender,
    dev_mode: bool,
    app_pid: u32,
    last_pid: u32,
    last_away_start: Option<std::time::Instant>,
}

thread_local! {
    static HOOK_CTX: RefCell<Option<FocusHookContext>> = const { RefCell::new(None) };
}

/// Helper function to retrieve process executable name by PID
fn get_process_name_by_pid(target_pid: u32) -> Option<String> {
    // SAFETY: Taking snapshot of processes to query process name by PID
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.ok()?;
    let mut entry = PROCESSENTRY32W::default();
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

    let mut name = None;
    // SAFETY: Querying first process entry in snapshot
    if unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok() {
        loop {
            if entry.th32ProcessID == target_pid {
                let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
                name = Some(String::from_utf16_lossy(&entry.szExeFile[..len]));
                break;
            }
            // SAFETY: Querying next process entry in snapshot
            if unsafe { Process32NextW(snapshot, &mut entry) }.is_err() {
                break;
            }
        }
    }

    // SAFETY: Closing snapshot handle
    unsafe {
        let _ = CloseHandle(snapshot);
    }

    name
}

// Callback invoked by Windows whenever the foreground window changes
unsafe extern "system" fn win_event_proc(
    _h_win_event_hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    if event != EVENT_SYSTEM_FOREGROUND {
        return;
    }

    HOOK_CTX.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let ctx = match borrow.as_mut() {
            Some(c) => c,
            None => return,
        };

        let mut pid = 0u32;
        // SAFETY: GetWindowThreadProcessId is called with valid pointers
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }

        if pid == 0 {
            return;
        }

        if pid == ctx.last_pid {
            return;
        }

        let now = now_ms();

        // Focus switched to external (non-whitelisted) application
        if pid != ctx.app_pid {
            let mut title_buf = [0u16; 256];
            // SAFETY: GetWindowTextW called with valid buffer to read window title
            let len = unsafe { GetWindowTextW(hwnd, &mut title_buf) } as usize;
            let title = String::from_utf16_lossy(&title_buf[..len]);

            let proc_name = get_process_name_by_pid(pid).unwrap_or_else(|| "unknown".to_string());

            ctx.last_pid = pid;
            if ctx.last_away_start.is_none() {
                ctx.last_away_start = Some(std::time::Instant::now());
            }

            if ctx.dev_mode {
                tracing::info!(
                    pid = pid,
                    process = proc_name.as_str(),
                    title = title.as_str(),
                    "Dev mode: app.focus.lost detected (logging only, not emitting event)"
                );
            } else {
                tracing::warn!(
                    pid = pid,
                    process = proc_name.as_str(),
                    title = title.as_str(),
                    "Foreground window changed to non-whitelisted application: app.focus.lost"
                );

                let event = RawEvent {
                    event_type: "app.focus.lost".to_string(),
                    source: EventSource::Os,
                    severity: Severity::Warning,
                    ts: now,
                    mono_ms: now,
                    payload: serde_json::json!({
                        "to": {
                            "pid": pid,
                            "process": proc_name,
                            "title": title,
                        }
                    }),
                    throttle_key: Some(format!("focus:{}", pid)),
                };
                let _ = ctx.bus.try_send(event);
            }
        } else {
            // Regained focus to this application
            let away_ms = ctx.last_away_start.map(|start| start.elapsed().as_millis() as u64).unwrap_or(0);
            if !ctx.dev_mode && ctx.last_away_start.is_some() {
                let _ = ctx.bus.try_send(RawEvent::new(
                    "app.focus.gained", EventSource::Os, Severity::Info,
                    serde_json::json!({ "away_ms": away_ms }), None,
                ));
            }
            ctx.last_pid = pid;
            ctx.last_away_start = None;

            tracing::info!(away_ms = away_ms, "Foreground focus returned to app");
        }
    });
}

pub struct FocusMonitor {
    thread_handle: Option<std::thread::JoinHandle<()>>,
    thread_id: Arc<AtomicU32>,
}

impl FocusMonitor {
    pub fn new() -> Self {
        Self {
            thread_handle: None,
            thread_id: Arc::new(AtomicU32::new(0)),
        }
    }
}

impl Default for FocusMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl Monitor for FocusMonitor {
    fn name(&self) -> &'static str {
        "focus"
    }

    fn start(&mut self, ctx: MonitorCtx) -> Result<(), MonitorError> {
        if self.thread_handle.is_some() {
            return Ok(()); // Idempotent
        }

        // SAFETY: GetCurrentProcessId safely queries the OS process id
        let app_pid = unsafe { GetCurrentProcessId() };

        let thread_id_arc = Arc::clone(&self.thread_id);
        let bus = ctx.bus.clone();
        let dev_mode = ctx.dev_mode;
        let shutdown = ctx.shutdown.clone();

        let (init_tx, init_rx) = std::sync::mpsc::channel();

        let handle = std::thread::Builder::new()
            .name("focus-monitor-hook".to_string())
            .spawn(move || {
                // SAFETY: GetCurrentThreadId retrieves the ID of this newly spawned thread
                let tid = unsafe { GetCurrentThreadId() };
                thread_id_arc.store(tid, Ordering::SeqCst);

                // Initialize thread-local hook context
                HOOK_CTX.with(|cell| {
                    *cell.borrow_mut() = Some(FocusHookContext {
                        bus,
                        dev_mode,
                        app_pid,
                        last_pid: app_pid,
                        last_away_start: None,
                    });
                });

                // SAFETY: SetWinEventHook with WINEVENT_OUTOFCONTEXT to receive EVENT_SYSTEM_FOREGROUND notifications.
                // The hook callback is dispatched via the message loop on this thread.
                let hook = unsafe {
                    SetWinEventHook(
                        EVENT_SYSTEM_FOREGROUND,
                        EVENT_SYSTEM_FOREGROUND,
                        None,
                        Some(win_event_proc),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT,
                    )
                };

                if hook.0.is_null() {
                    tracing::error!("Failed to install SetWinEventHook for EVENT_SYSTEM_FOREGROUND");
                    let _ = init_tx.send(false);
                    return;
                }

                let _ = init_tx.send(true);
                tracing::info!("FocusMonitor hook installed on thread {}", tid);

                // Run thread message pump
                let mut msg = MSG::default();
                // SAFETY: GetMessageW retrieves window/thread messages for this thread
                while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
                    // SAFETY: Translate and dispatch messages to window/hook procedures
                    unsafe {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }

                // Cleanup hook
                // SAFETY: UnhookWinEvent safely unregisters the hook created on this thread
                unsafe {
                    let _ = UnhookWinEvent(hook);
                }

                HOOK_CTX.with(|cell| {
                    *cell.borrow_mut() = None;
                });

                tracing::info!("FocusMonitor thread stopped and hook uninstalled");
            })
            .map_err(|e| MonitorError::Init(format!("Failed to spawn focus thread: {}", e)))?;

        let initialized = init_rx
            .recv()
            .map_err(|e| MonitorError::Init(format!("Focus hook init channel failed: {}", e)))?;

        if !initialized {
            return Err(MonitorError::Init("SetWinEventHook returned null".to_string()));
        }

        self.thread_handle = Some(handle);

        // Spawn a watcher to post WM_QUIT if cancellation token is cancelled
        let thread_id_for_cancel = Arc::clone(&self.thread_id);
        tokio::spawn(async move {
            shutdown.cancelled().await;
            let tid = thread_id_for_cancel.load(Ordering::SeqCst);
            if tid != 0 {
                // SAFETY: PostThreadMessageW sends WM_QUIT to terminate the hook thread message loop
                unsafe {
                    let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
                }
            }
        });

        Ok(())
    }

    fn stop(&mut self) {
        let tid = self.thread_id.swap(0, Ordering::SeqCst);
        if tid != 0 {
            // SAFETY: PostThreadMessageW sends WM_QUIT to terminate the hook thread message loop
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }

        if let Some(handle) = self.thread_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for FocusMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}
