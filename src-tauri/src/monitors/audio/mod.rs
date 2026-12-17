// Audio Monitor - Voice Activity Detection
// Submodules: capture, vad, detector

pub mod capture;
pub mod detector;
mod meter;
pub use meter::{AudioStatus, Meter};
pub mod vad;

use crate::monitors::{Monitor, MonitorCtx, MonitorError};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// Exercise the same native stream as the exam. Discard all microphone data.
pub fn check_microphone() -> Result<(), String> {
    vad::SileroVAD::load()
        .and_then(|mut model| model.process_chunk(&[0.; 512]))
        .map_err(|error| {
            tracing::warn!(%error, "Audio model unavailable");
            "Không tải được mô hình giọng nói. Hãy kiểm tra bản cài đặt.".to_owned()
        })?;
    capture::run_capture(|samples| samples.is_empty(), CancellationToken::new()).map_err(|error| {
        tracing::warn!(%error, "Microphone unavailable");
        "Kiểm tra micro mặc định và quyền micro cho ứng dụng máy tính trong Windows.".to_owned()
    })
}

pub struct AudioMonitor {
    cancel: Option<CancellationToken>,
    handle: Option<tokio::task::JoinHandle<()>>,
}

impl AudioMonitor {
    pub fn new() -> Self {
        Self {
            cancel: None,
            handle: None,
        }
    }
}

impl Monitor for AudioMonitor {
    fn name(&self) -> &'static str {
        "audio"
    }

    fn start(&mut self, ctx: MonitorCtx) -> Result<(), MonitorError> {
        if self.cancel.is_some() {
            return Ok(()); // Already started
        }

        let meter = ctx
            .audio
            .ok_or_else(|| MonitorError::Init("Missing audio meter".into()))?;
        let cancel = ctx.shutdown.child_token();
        self.cancel = Some(cancel.clone());

        // Create channel for audio samples from capture thread to VAD processor
        let (sample_tx, sample_rx) = mpsc::channel::<Vec<f32>>(100);

        // Start audio capture thread (std::thread for cpal callback)
        let capture_cancel = cancel.clone();
        std::thread::spawn(move || {
            if let Err(e) = capture::run_capture(
                |samples| sample_tx.blocking_send(samples).is_ok(),
                capture_cancel,
            ) {
                tracing::error!("Audio capture error: {}", e);
            }
        });

        // Start VAD processor task
        let handle = tokio::spawn(async move {
            if let Err(e) =
                detector::run_detector(sample_rx, ctx.bus.clone(), cancel.clone(), &meter,
                    ctx.evidence_stop, ctx.upload_evidence).await
            {
                if cancel.is_cancelled() {
                    return;
                }
                meter.fail();
                cancel.cancel();
                let _ = ctx
                    .bus
                    .send(crate::events::model::RawEvent::new(
                        "MONITOR_FAILED",
                        crate::events::model::EventSource::App,
                        crate::events::model::Severity::Warning,
                        serde_json::json!({"monitor":"audio","error":e.to_string()}),
                        None,
                    ))
                    .await;
                tracing::error!("Audio detector error: {}", e);
            }
        });

        self.handle = Some(handle);
        tracing::info!("Audio monitor started");
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.cancel();
        }
        if let Some(handle) = self.handle.take() {
            handle.abort();
        }
        tracing::info!("Audio monitor stopped");
    }
}

impl Default for AudioMonitor {
    fn default() -> Self {
        Self::new()
    }
}
