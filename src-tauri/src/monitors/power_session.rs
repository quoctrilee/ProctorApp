// Power and Session Monitor: handles WM_WTSSESSION_CHANGE and WM_POWERBROADCAST messages.
// - WTS_SESSION_LOCK -> emit `session.locked` event
// - WTS_SESSION_UNLOCK -> emit `session.unlocked` event
// - PBT_APMSUSPEND -> emit `power.suspend` event
// - PBT_APMRESUMESUSPEND -> emit `power.resume` event
// In dev mode: logs only, does not emit event.

use tokio::task::JoinHandle;

use crate::events::model::{EventSource, RawEvent, Severity};
use crate::events::pipeline::now_ms;
use crate::monitors::{Monitor, MonitorCtx, MonitorError};
use crate::platform::windows::{
    subscribe, Win32Message, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND,
    WTS_SESSION_LOCK, WTS_SESSION_UNLOCK, WTS_REMOTE_CONNECT,
};

pub struct PowerSessionMonitor {
    task: Option<JoinHandle<()>>,
}

impl PowerSessionMonitor {
    pub fn new() -> Self {
        Self { task: None }
    }
}

impl Default for PowerSessionMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl Monitor for PowerSessionMonitor {
    fn name(&self) -> &'static str {
        "power_session"
    }

    fn start(&mut self, ctx: MonitorCtx) -> Result<(), MonitorError> {
        if self.task.is_some() {
            return Ok(()); // Idempotent
        }

        let shutdown = ctx.shutdown.clone();
        let bus = ctx.bus.clone();
        let dev_mode = ctx.dev_mode;
        let policy = ctx.policy;

        let mut win32_rx = subscribe();

        let task = tokio::spawn(async move {
            let mut suspended = None;
            loop {
                tokio::select! {
                    _ = shutdown.cancelled() => {
                        tracing::debug!("PowerSessionMonitor: shutdown signal received");
                        break;
                    }
                    msg = win32_rx.recv() => {
                        match msg {
                            Ok(Win32Message::WtsSessionChange { event_type, session_id }) => {
                                let now = now_ms();
                                match event_type {
                                    WTS_SESSION_LOCK => {
                                        if dev_mode {
                                            tracing::info!(
                                                session_id = session_id,
                                                "Dev mode: session.locked detected (logging only, not emitting)"
                                            );
                                        } else {
                                            tracing::warn!(
                                                session_id = session_id,
                                                "Windows session locked: session.locked"
                                            );

                                            let event = RawEvent {
                                                event_type: "session.locked".to_string(),
                                                source: EventSource::Os,
                                                severity: Severity::Warning,
                                                ts: now,
                                                mono_ms: now,
                                                payload: serde_json::json!({
                                                    "ts": now,
                                                    "session_id": session_id,
                                                }),
                                                throttle_key: Some("session_lock".to_string()),
                                            };
                                            let _ = bus.try_send(event);
                                        }
                                    }
                                    WTS_SESSION_UNLOCK => {
                                        if dev_mode {
                                            tracing::info!(
                                                session_id = session_id,
                                                "Dev mode: session.unlocked detected (logging only, not emitting)"
                                            );
                                        } else {
                                            tracing::info!(
                                                session_id = session_id,
                                                "Windows session unlocked: session.unlocked"
                                            );

                                            let event = RawEvent {
                                                event_type: "session.unlocked".to_string(),
                                                source: EventSource::Os,
                                                severity: Severity::Info,
                                                ts: now,
                                                mono_ms: now,
                                                payload: serde_json::json!({
                                                    "ts": now,
                                                    "session_id": session_id,
                                                }),
                                                throttle_key: Some("session_unlock".to_string()),
                                            };
                                            let _ = bus.try_send(event);
                                        }
                                    }
                                    WTS_REMOTE_CONNECT if !dev_mode => {
                                        let _ = bus.try_send(RawEvent::new(
                                            "REMOTE_SESSION_DETECTED", EventSource::Os, Severity::Critical,
                                            serde_json::json!({}), Some("wts_remote_connect".into()),
                                        ));
                                    }
                                    _ => {
                                        tracing::debug!(
                                            event_type = event_type,
                                            session_id = session_id,
                                            "Unhandled WTS session event"
                                        );
                                    }
                                }
                            }
                            Ok(Win32Message::PowerBroadcast { event_type }) => {
                                let now = now_ms();
                                match event_type {
                                    PBT_APMSUSPEND if suspended != Some(true) => {
                                        suspended = Some(true);
                                        if dev_mode {
                                            tracing::info!(
                                                "Dev mode: power.suspend detected (logging only, not emitting)"
                                            );
                                        } else {
                                            tracing::warn!("System suspending: power.suspend");

                                            let event = RawEvent {
                                                event_type: "power.suspend".to_string(),
                                                source: EventSource::Os,
                                                severity: Severity::Warning,
                                                ts: now,
                                                mono_ms: now,
                                                payload: serde_json::json!({
                                                    "ts": now
                                                }),
                                                throttle_key: Some("power_suspend".to_string()),
                                            };
                                            let _ = bus.try_send(event);
                                        }
                                    }
                                    PBT_APMRESUMESUSPEND | PBT_APMRESUMEAUTOMATIC if suspended != Some(false) => {
                                        suspended = Some(false);
                                        if dev_mode {
                                            tracing::info!(
                                                "Dev mode: power.resume detected (logging only, not emitting)"
                                            );
                                        } else {
                                            tracing::info!("System resuming: power.resume");

                                            let event = RawEvent {
                                                event_type: "power.resume".to_string(),
                                                source: EventSource::Os,
                                                severity: Severity::Info,
                                                ts: now,
                                                mono_ms: now,
                                                payload: serde_json::json!({
                                                    "ts": now
                                                }),
                                                throttle_key: Some("power_resume".to_string()),
                                            };
                                            let _ = bus.try_send(event);
                                        }
                                    }
                                    _ => {
                                        tracing::debug!(event_type = event_type, "Unhandled power broadcast event");
                                    }
                                }
                            }
                            Ok(Win32Message::UsbChange { attached }) if policy.usb_guard && !dev_mode => {
                                let (kind, severity) = if attached {
                                    ("USB_DEVICE_ATTACHED", Severity::Warning)
                                } else {
                                    ("USB_DEVICE_DETACHED", Severity::Info)
                                };
                                let _ = bus.try_send(RawEvent::new(
                                    kind, EventSource::Os, severity, serde_json::json!({}), None,
                                ));
                            }
                            Ok(Win32Message::TimeChange) if policy.integrity_check && !dev_mode => {
                                let _ = bus.try_send(RawEvent::new(
                                    "SYSTEM_TIME_CHANGED", EventSource::Os, Severity::Warning,
                                    serde_json::json!({}), Some("time_change".into()),
                                ));
                            }
                            Ok(_) => {}
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                                tracing::warn!("PowerSessionMonitor: broadcast receiver lagged");
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                                tracing::debug!("PowerSessionMonitor: broadcast channel closed");
                                break;
                            }
                        }
                    }
                }
            }
            tracing::info!("PowerSessionMonitor task stopped");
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

impl Drop for PowerSessionMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}
