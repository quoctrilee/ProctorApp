mod head;
mod native;
mod recognition;
mod runtime;
mod signals;
#[cfg(test)]
mod tests;

use super::{Monitor, MonitorCtx, MonitorError};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use native::{Camera, Frame};
use recognition::FrameResult;
use runtime::Engine;
use serde::Serialize;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

#[derive(Serialize)]
pub struct Packet {
    jpeg: String,
    result: FrameResult,
    head: head::Reading,
}

struct Preview {
    visible: bool,
    generation: u64,
    latest: Option<Packet>,
    error: Option<&'static str>,
    hint: Option<&'static str>,
}

#[derive(Serialize)]
pub struct ViewStatus {
    visible: bool,
    hint: Option<&'static str>,
}

/// One feed per exam. Only the local preview webview can take images from it.
pub struct Feed(Mutex<Preview>);

impl Feed {
    pub fn new() -> Self {
        Self(Mutex::new(Preview {
            visible: true,
            generation: 0,
            latest: None,
            error: None,
            hint: None,
        }))
    }
    fn state(&self) -> std::sync::MutexGuard<'_, Preview> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn visible(&self) -> bool {
        self.state().visible
    }
    pub fn status(&self) -> ViewStatus {
        let state = self.state();
        ViewStatus {
            visible: state.visible,
            hint: state.error.or(state.hint),
        }
    }
    pub fn show(&self, visible: bool) {
        let mut state = self.state();
        if state.visible != visible {
            state.visible = visible;
            state.generation += 1;
            state.latest = None;
        }
    }
    pub fn take(&self) -> Result<Option<Packet>, &'static str> {
        let mut state = self.state();
        if !state.visible {
            return Err("hidden");
        }
        if let Some(error) = state.error {
            return Err(error);
        }
        Ok(state.latest.take())
    }
    fn fail(&self, reason: &'static str) {
        let mut state = self.state();
        state.latest = None;
        state.hint = None;
        state.error = Some(reason);
    }
    fn publish(
        &self,
        result: FrameResult,
        jpeg: Option<String>,
        generation: u64,
        head: head::Reading,
    ) {
        let mut state = self.state();
        state.error = None;
        let count = result.face_count();
        let phone = result.has_phone();
        state.hint = match (phone, count) {
            (true, _) => Some("phone"),
            (_, 0) => Some("no_face"),
            (_, 1) => head.hint,
            _ => Some("multiple_faces"),
        };
        if state.visible && generation == state.generation {
            state.latest = jpeg.map(|jpeg| Packet { jpeg, result, head });
        }
    }
}

pub struct WebcamMonitor {
    feed: Arc<Feed>,
    stop: Option<CancellationToken>,
}

impl WebcamMonitor {
    pub fn new(feed: Arc<Feed>) -> Self {
        Self { feed, stop: None }
    }
}

impl Monitor for WebcamMonitor {
    fn name(&self) -> &'static str {
        "webcam"
    }

    fn start(&mut self, ctx: MonitorCtx) -> Result<(), MonitorError> {
        if self.stop.is_some() {
            return Ok(());
        }
        let stop = ctx.shutdown.child_token();
        self.stop = Some(stop.clone());
        let feed = self.feed.clone();
        tokio::spawn(async move {
            tokio::select! {
                biased;
                _ = stop.cancelled() => {}
                result = monitor(&feed, &stop, &ctx) => {
                    if let Err(error) = result {
                        tracing::warn!(%error,"Webcam monitor unavailable");
                        feed.fail("runtime");
                        let _ = ctx.bus.try_send(crate::events::model::RawEvent::new(
                            "MONITOR_FAILED", crate::events::model::EventSource::App,
                            crate::events::model::Severity::Warning,
                            serde_json::json!({"monitor":"webcam"}), None,
                        ));
                    }
                }
            }
            stop.cancel();
        });
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.cancel();
        }
        self.feed.show(false);
    }
}

struct Capture {
    at: Instant,
    frame: Frame,
}

// Keep the MSMF handle on one thread. A slow model never queues older frames.
fn capture(tx: watch::Sender<Option<Arc<Capture>>>, stop: CancellationToken) {
    let mut id = 0;
    while !stop.is_cancelled() && !tx.is_closed() {
        if let Ok(mut camera) = Camera::open() {
            while !stop.is_cancelled() && !tx.is_closed() {
                let Ok(frame) = camera.read(id) else { break };
                id += 1;
                tx.send_replace(Some(Arc::new(Capture {
                    frame,
                    at: Instant::now(),
                })));
            }
        }
        tx.send_replace(None);
        std::thread::sleep(Duration::from_millis(1000));
    }
}

async fn monitor(
    feed: &Arc<Feed>,
    stop: &CancellationToken,
    ctx: &MonitorCtx,
) -> anyhow::Result<()> {
    let bus = &ctx.bus;
    let (frame_bus, mut detections) = tokio::sync::mpsc::channel(10);
    let mut saved = 0;
    let mut signals = signals::Signals::default();
    let mut engine = tokio::task::spawn_blocking(|| {
        let exe = std::env::current_exe()?;
        Engine::load(&exe.with_file_name("resources"))
    })
    .await??;
    let (tx, mut rx) = watch::channel(None);
    let capture_stop = stop.clone();
    std::thread::Builder::new()
        .name("webcam-capture".into())
        .spawn(move || capture(tx, capture_stop))?;
    loop {
        match tokio::time::timeout(Duration::from_secs(3), rx.changed()).await {
            Ok(Ok(())) => {}
            Ok(Err(_)) => anyhow::bail!("capture stopped"),
            Err(_) => {
                signals.lost(bus);
                feed.fail("camera");
                continue;
            }
        }
        let Some(capture) = rx.borrow_and_update().clone() else {
            signals.lost(bus);
            feed.fail("camera");
            continue;
        };
        let generation = feed.state().generation;
        let view = feed.clone();
        // Moving the two sessions through the blocking pool keeps Tokio and the UI responsive.
        let (returned, result) = tokio::task::spawn_blocking(move || {
            let result = engine.infer(&capture.frame).and_then(|result| {
                if capture.at.elapsed() > Duration::from_secs(3) {
                    anyhow::bail!("stale frame");
                }
                let jpeg = if view.visible() {
                    Some(STANDARD.encode(capture.frame.jpeg()?))
                } else {
                    None
                };
                Ok((result, jpeg))
            });
            (engine, (result, capture))
        })
        .await?;
        engine = returned;
        if stop.is_cancelled() {
            break;
        }
        if rx.borrow().is_none() {
            signals.lost(bus);
            feed.fail("camera");
            continue;
        }
        let (result, capture) = result;
        match result {
            Ok((result, jpeg)) => {
                let now = Instant::now();
                signals.observe(now, result.risk_signals(), &frame_bus);
                let head = signals.head.observe(now, result.head_sample(), &frame_bus);
                feed.publish(result, jpeg, generation, head);
                // Attach only the frame that triggered a confirmed detection, even with preview hidden.
                while let Ok(mut event) = detections.try_recv() {
                    if event.event_type == "WEBCAM_DETECTED" && ctx.upload_evidence
                        && !ctx.evidence_stop.is_cancelled() && saved < 10
                    {
                        let source = capture.clone();
                        let photo = tokio::task::spawn_blocking(move || save_photo(&source.frame)).await;
                        if let Ok(Ok((name, sha))) = photo {
                            event.payload["image_path"] = name.into();
                            event.payload["image_sha256"] = sha.into();
                            saved += 1;
                        } else {
                            event.payload["evidence_status"] = "failed".into();
                        }
                    }
                    if bus.send(event).await.is_err() { return Ok(()); }
                }
            }
            Err(_) => {
                signals.lost(bus);
                feed.fail("inference");
            }
        }
    }
    Ok(())
}

fn save_photo(frame: &Frame) -> anyhow::Result<(String, String)> {
    use sha2::{Digest, Sha256};
    let bytes = frame.jpeg()?;
    anyhow::ensure!(bytes.len() <= 1_048_576);
    let dir = dirs_next::data_local_dir().ok_or_else(|| anyhow::anyhow!("Missing data directory"))?
        .join("ProctorApp/data/webcam-evidence");
    std::fs::create_dir_all(&dir)?;
    let name = format!("{}.jpg", uuid::Uuid::now_v7().simple());
    std::fs::write(dir.join(&name), &bytes)?;
    Ok((name, hex::encode(Sha256::digest(&bytes))))
}
