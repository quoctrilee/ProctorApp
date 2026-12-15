// Clipboard Monitor: listens for clipboard change notifications via WM_CLIPBOARDUPDATE.
// Clears clipboard when session starts.
// Emits `clipboard.change` event (NO content in payload — only `{ ts: N }`).
// In dev mode: logs only, does not emit event.

use tokio::task::JoinHandle;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::DataExchange::{CloseClipboard, CountClipboardFormats, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard};

use crate::events::model::{EventSource, RawEvent, Severity};
use crate::events::pipeline::now_ms;
use crate::monitors::{Monitor, MonitorCtx, MonitorError};
use crate::platform::windows::{subscribe, Win32Message};

/// Clear the system clipboard. Retries up to 5 times in case another application holds the clipboard lock.
pub fn clear_system_clipboard() -> bool {
    clear_clipboard().is_some()
}

fn clear_clipboard() -> Option<u32> {
    for _ in 0..5 {
        // SAFETY: OpenClipboard opens the clipboard for examination/modification
        unsafe {
            if OpenClipboard(HWND::default()).is_ok() {
                // SAFETY: EmptyClipboard removes all data and assigns ownership
                let cleared = CountClipboardFormats() == 0 || EmptyClipboard().is_ok();
                let sequence = GetClipboardSequenceNumber();
                // SAFETY: CloseClipboard releases the clipboard lock
                let _ = CloseClipboard();
                return cleared.then_some(sequence);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    None
}

pub struct ClipboardMonitor {
    task: Option<JoinHandle<()>>,
}

impl ClipboardMonitor {
    pub fn new() -> Self {
        Self { task: None }
    }
}

impl Default for ClipboardMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl Monitor for ClipboardMonitor {
    fn name(&self) -> &'static str {
        "clipboard"
    }

    fn start(&mut self, ctx: MonitorCtx) -> Result<(), MonitorError> {
        if self.task.is_some() {
            return Ok(()); // Idempotent
        }

        let shutdown = ctx.shutdown.clone();
        let bus = ctx.bus.clone();
        let dev_mode = ctx.dev_mode;
        let policy_clear = ctx.policy.clear_clipboard;

        // Clear clipboard when session starts
        if policy_clear {
            let cleared = clear_system_clipboard();
            tracing::info!(cleared = cleared, "Clipboard cleared at session start");
        }

        // Subscribe to Win32 broadcast messages for WM_CLIPBOARDUPDATE
        let mut win32_rx = subscribe();

        let task = tokio::spawn(async move {
            let mut cleared_sequence = None;
            let mut last_reported = None;
            loop {
                tokio::select! {
                    _ = shutdown.cancelled() => {
                        tracing::debug!("ClipboardMonitor: shutdown signal received");
                        break;
                    }
                    msg = win32_rx.recv() => {
                        match msg {
                            Ok(Win32Message::ClipboardUpdate) => {
                                let sequence = unsafe { GetClipboardSequenceNumber() };
                                // Windows also notifies this listener about our own empty operation.
                                if sequence != 0 && (cleared_sequence == Some(sequence) || last_reported == Some(sequence)) {
                                    continue;
                                }
                                last_reported = Some(sequence);
                                let now = now_ms();

                                if dev_mode {
                                    tracing::info!(
                                        ts = now,
                                        "Dev mode: clipboard.change detected (logging only, not emitting)"
                                    );
                                } else {
                                    tracing::warn!(
                                        ts = now,
                                        "Clipboard change detected: clipboard.change"
                                    );

                                    // Emit clipboard.change (NO content in payload — only { ts: N })
                                    let event = RawEvent {
                                        event_type: "clipboard.change".to_string(),
                                        source: EventSource::Os,
                                        severity: Severity::Warning,
                                        ts: now,
                                        mono_ms: now,
                                        payload: serde_json::json!({
                                            "ts": now
                                        }),
                                        throttle_key: Some("clipboard".to_string()),
                                    };
                                    let _ = bus.try_send(event);

                                    // If policy enforces clearing clipboard, clear it after detection
                                    if policy_clear {
                                        cleared_sequence = tokio::task::spawn_blocking(clear_clipboard).await.ok().flatten();
                                    }
                                }
                            }
                            Ok(_) => {} // Ignore other messages
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                                tracing::warn!("ClipboardMonitor: broadcast receiver lagged");
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                                tracing::debug!("ClipboardMonitor: broadcast channel closed");
                                break;
                            }
                        }
                    }
                }
            }
            tracing::info!("ClipboardMonitor task stopped");
        });

        self.task = Some(task);
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

impl Drop for ClipboardMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}
