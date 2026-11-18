// Display Monitor: tracks monitor count changes using EnumDisplayMonitors.
// Emits `monitor.count` event with `{ count: N }` payload on start and changes.
// On count change (increase), emits `monitor.added` event.
// Polls every 5s or reacts immediately to WM_DISPLAYCHANGE messages.
// In dev mode: logs only, does not emit event.

use tokio::task::JoinHandle;
use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};

use crate::events::model::{EventSource, RawEvent, Severity};
use crate::events::pipeline::now_ms;
use crate::monitors::{Monitor, MonitorCtx, MonitorError};
use crate::platform::windows::{subscribe, Win32Message};

// Callback for EnumDisplayMonitors
unsafe extern "system" fn monitor_enum_proc(
    _hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let count_ptr = lparam.0 as *mut usize;
    if !count_ptr.is_null() {
        *count_ptr += 1;
    }
    BOOL(1)
}

/// Query the current number of active display monitors using Win32 EnumDisplayMonitors
pub fn get_display_count() -> usize {
    let mut count: usize = 0;
    // SAFETY: Calling EnumDisplayMonitors with valid callback and pointer to count
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(monitor_enum_proc),
            LPARAM(&mut count as *mut usize as isize),
        );
    }
    count
}

pub struct DisplayMonitor {
    task: Option<JoinHandle<()>>,
}

impl DisplayMonitor {
    pub fn new() -> Self {
        Self { task: None }
    }
}

impl Default for DisplayMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl Monitor for DisplayMonitor {
    fn name(&self) -> &'static str {
        "display"
    }

    fn start(&mut self, ctx: MonitorCtx) -> Result<(), MonitorError> {
        if self.task.is_some() {
            return Ok(()); // Idempotent
        }

        let shutdown = ctx.shutdown.clone();
        let bus = ctx.bus.clone();
        let dev_mode = ctx.dev_mode;

        // Baseline display count
        let initial_count = get_display_count();
        let now = now_ms();

        if dev_mode {
            tracing::info!(
                count = initial_count,
                "Dev mode: initial monitor.count (logging only)"
            );
        } else {
            tracing::info!(count = initial_count, "Initial monitor count recorded");
            let event = RawEvent {
                event_type: "monitor.count".to_string(),
                source: EventSource::Os,
                severity: Severity::Info,
                ts: now,
                mono_ms: now,
                payload: serde_json::json!({
                    "count": initial_count
                }),
                throttle_key: None,
            };
            let _ = bus.try_send(event);
        }

        // Subscribe to Win32 broadcast messages for WM_DISPLAYCHANGE
        let mut win32_rx = subscribe();

        let task = tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            let mut last_count = initial_count;

            loop {
                let trigger_source: &'static str = tokio::select! {
                    _ = shutdown.cancelled() => {
                        tracing::debug!("DisplayMonitor: shutdown signal received");
                        break;
                    }
                    _ = interval.tick() => "timer",
                    msg = win32_rx.recv() => {
                        match msg {
                            Ok(Win32Message::DisplayChange { .. }) => "wm_displaychange",
                            Ok(_) => continue, // Ignore other Win32 messages
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => "wm_displaychange_lagged",
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                                tracing::debug!("DisplayMonitor: Win32 message channel closed");
                                break;
                            }
                        }
                    }
                };

                let current_count = tokio::task::spawn_blocking(get_display_count)
                    .await
                    .unwrap_or(last_count);

                if current_count != last_count {
                    let now = now_ms();
                    tracing::info!(
                        trigger = trigger_source,
                        previous = last_count,
                        current = current_count,
                        "Display count changed"
                    );

                    if current_count > last_count {
                        if dev_mode {
                            tracing::info!(
                                count = current_count,
                                previous = last_count,
                                "Dev mode: monitor.added detected (logging only)"
                            );
                        } else {
                            tracing::warn!(
                                count = current_count,
                                previous = last_count,
                                "Display monitor added: monitor.added"
                            );

                            let added_event = RawEvent {
                                event_type: "monitor.added".to_string(),
                                source: EventSource::Os,
                                severity: Severity::Warning,
                                ts: now,
                                mono_ms: now,
                                payload: serde_json::json!({
                                    "count": current_count,
                                    "previous": last_count,
                                }),
                                throttle_key: Some("monitor_change".to_string()),
                            };
                            let _ = bus.try_send(added_event);
                        }
                    }

                    if dev_mode {
                        tracing::info!(
                            count = current_count,
                            "Dev mode: monitor.count updated (logging only)"
                        );
                    } else {
                        let count_event = RawEvent {
                            event_type: "monitor.count".to_string(),
                            source: EventSource::Os,
                            severity: Severity::Info,
                            ts: now,
                            mono_ms: now,
                            payload: serde_json::json!({
                                "count": current_count
                            }),
                            throttle_key: None,
                        };
                        let _ = bus.try_send(count_event);
                    }

                    last_count = current_count;
                }
            }

            tracing::info!("DisplayMonitor task stopped");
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

impl Drop for DisplayMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}
