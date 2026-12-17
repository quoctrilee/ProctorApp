// OS Monitors - M6 implementation
// Submodules: focus, process, display, clipboard, power_session, webcam, audio

pub mod audio;
pub mod clipboard;
pub mod display;
pub mod focus;
pub mod power_session;
pub mod process;
pub mod webcam;

use std::sync::Arc;
use crate::events::model::{EventSource, RawEvent, Severity};
use crate::events::pipeline::now_ms;
use crate::session::policy::Policy;

/// ort permits one environment per process, even after the last session drops.
/// Keep it alive between preflight, retries and concurrent exam monitors.
fn onnx_environment(resources: &std::path::Path) -> anyhow::Result<ort::environment::Environment> {
    use std::sync::Mutex;
    static ENV: Mutex<Option<ort::environment::Environment>> = Mutex::new(None);
    let mut shared = ENV.lock().map_err(|_| anyhow::anyhow!("ONNX initialization failed"))?;
    if let Some(env) = shared.as_ref() {
        return Ok(env.clone());
    }
    let env = ort::init_from(resources.join("webcam/onnxruntime.dll"))?.build()?;
    *shared = Some(env.clone());
    Ok(env)
}

/// Sender type for the event bus channel
pub type EventSender = tokio::sync::mpsc::Sender<RawEvent>;

/// Context provided to each monitor at startup
#[derive(Clone)]
pub struct MonitorCtx {
    pub audio: Option<Arc<audio::Meter>>,
    pub webcam: Option<Arc<webcam::Feed>>,
    pub bus: EventSender,
    pub evidence_stop: tokio_util::sync::CancellationToken,
    pub upload_evidence: bool,
    pub shutdown: tokio_util::sync::CancellationToken,
    pub dev_mode: bool,
    pub policy: Arc<Policy>,
}

impl MonitorCtx {
    pub fn new(
        bus: EventSender,
        shutdown: tokio_util::sync::CancellationToken,
        dev_mode: bool,
        policy: Arc<Policy>,
    ) -> Self {
        Self {
            audio: policy.enable_microphone.then(|| Arc::new(audio::Meter::default())),
            webcam: None,
            bus,
            evidence_stop: Default::default(),
            upload_evidence: false,
            shutdown,
            dev_mode,
            policy,
        }
    }
}

/// Error type for monitor operations
#[derive(Debug, thiserror::Error)]
pub enum MonitorError {
    #[error("Monitor initialization failed: {0}")]
    Init(String),
    #[error("Monitor runtime error: {0}")]
    Runtime(String),
}

/// Trait that all monitors must implement.
/// Monitors that need a Win32 message loop run on a separate std thread,
/// stopped via PostThreadMessageW(WM_QUIT).
pub trait Monitor: Send {
    fn name(&self) -> &'static str;

    /// Start the monitor. MUST be idempotent and non-blocking (spawn a task/thread).
    /// If start() fails: log MONITOR_FAILED (warning), HUD shows light warning,
    /// other monitors continue running.
    fn start(&mut self, ctx: MonitorCtx) -> Result<(), MonitorError>;

    /// Stop the monitor. MUST be idempotent and not block more than 2 seconds.
    fn stop(&mut self);
}

/// Container holding all active running monitors, ensuring clean shutdown on drop
pub struct ActiveMonitors {
    pub audio: Option<Arc<audio::Meter>>,
    pub monitors: Vec<Box<dyn Monitor>>,
}

impl ActiveMonitors {
    /// Stop all running monitors
    pub fn stop_all(&mut self) {
        for monitor in &mut self.monitors {
            monitor.stop();
        }
        self.monitors.clear();
    }
}

impl std::ops::Deref for ActiveMonitors {
    type Target = [Box<dyn Monitor>];
    fn deref(&self) -> &Self::Target {
        &self.monitors
    }
}

impl std::ops::DerefMut for ActiveMonitors {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.monitors
    }
}

impl Drop for ActiveMonitors {
    fn drop(&mut self) {
        self.stop_all();
    }
}

/// Start all OS monitors given a MonitorCtx.
/// If any monitor fails to start, logs MONITOR_FAILED and emits a warning event,
/// while allowing other monitors to start and run.
pub fn start_all_monitors(ctx: MonitorCtx) -> ActiveMonitors {
    let mut monitor_list: Vec<Box<dyn Monitor>> = vec![
        Box::new(focus::FocusMonitor::new()),
        Box::new(power_session::PowerSessionMonitor::new()),
    ];

    if ctx.policy.monitor_guard {
        monitor_list.push(Box::new(display::DisplayMonitor::new()));
    }
    if ctx.policy.clear_clipboard {
        monitor_list.push(Box::new(clipboard::ClipboardMonitor::new()));
    }
    if ctx.policy.block_processes {
        monitor_list.push(Box::new(process::ProcessMonitor::new()));
    }
    if let Some(feed) = &ctx.webcam {
        monitor_list.push(Box::new(webcam::WebcamMonitor::new(feed.clone())));
    }

    // Add audio monitor if microphone is enabled
    if ctx.policy.enable_microphone {
        monitor_list.push(Box::new(audio::AudioMonitor::new()));
    }

    let mut started: Vec<Box<dyn Monitor>> = Vec::new();

    for mut monitor in monitor_list {
        let name = monitor.name();
        match monitor.start(ctx.clone()) {
            Ok(()) => {
                tracing::info!(monitor = name, "Monitor started successfully");
                started.push(monitor);
            }
            Err(e) => {
                tracing::warn!(monitor = name, error = %e, "MONITOR_FAILED: Failed to start monitor");
                let event = RawEvent {
                    event_type: "MONITOR_FAILED".to_string(),
                    source: EventSource::App,
                    severity: Severity::Warning,
                    ts: now_ms(),
                    mono_ms: now_ms(),
                    payload: serde_json::json!({
                        "monitor": name,
                        "error": e.to_string(),
                    }),
                    throttle_key: None,
                };
                let _ = ctx.bus.try_send(event);
            }
        }
    }

    ActiveMonitors { monitors: started, audio: ctx.audio }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use tokio_util::sync::CancellationToken;

    #[tokio::test]
    async fn test_display_monitor_count() {
        let count = display::get_display_count();
        assert!(count >= 1, "There should be at least one display monitor");
    }

    #[tokio::test]
    async fn test_process_snapshot() {
        let processes = process::snapshot_processes().expect("process snapshot should succeed");
        assert!(!processes.is_empty(), "Process snapshot should not be empty");
        // Verify current process is present
        let current_pid = unsafe { windows::Win32::System::Threading::GetCurrentProcessId() };
        let found = processes.values().any(|&pid| pid == current_pid);
        assert!(found, "Current process PID should be present in process snapshot");
    }

    #[tokio::test]
    async fn test_clipboard_clear() {
        let result = clipboard::clear_system_clipboard();
        assert!(result, "clear_system_clipboard should succeed");
    }

    #[tokio::test]
    async fn test_hidden_window_lifecycle() {
        let _rx = crate::platform::windows::subscribe();
        crate::platform::windows::ensure_hidden_window_running();
        // Give the thread a moment to initialize
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        crate::platform::windows::stop_hidden_window();
    }

    #[tokio::test]
    async fn test_start_and_stop_all_monitors_dev_mode() {
        let (bus_tx, _bus_rx) = tokio::sync::mpsc::channel(100);
        let shutdown = CancellationToken::new();
        let policy = Arc::new(Policy::default());

        let ctx = MonitorCtx::new(bus_tx, shutdown.clone(), true, policy);
        let mut active = start_all_monitors(ctx);

        assert_eq!(active.len(), 5, "Expected 5 monitors to start");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        active.stop_all();
        assert_eq!(active.len(), 0, "Monitors should be cleared after stop_all");
    }
}

