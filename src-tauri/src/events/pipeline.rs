use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, oneshot, Notify};
use uuid::Uuid;

use crate::error::AppResult;

use super::{
    hash::compute_hash,
    model::{Event, EventSummary, RawEvent},
    throttle::{is_throttled_type, Throttle},
};

/// Commands sent to the pipeline task
enum PipelineCmd {
    Event(RawEvent),
    Shutdown(Option<oneshot::Sender<()>>),
}

/// The event pipeline: receives RawEvents, assigns id/seq/hash,
/// writes to SQLite (via callback), notifies sync service.
pub struct EventPipeline {
    tx: mpsc::Sender<PipelineCmd>,
}

impl EventPipeline {
    /// Start the pipeline task.
    /// `on_event`: called with each fully processed Event (runs in spawn_blocking)
    /// `on_summary`: called with EventSummary to emit to UI
    /// `notify_sync`: notified after each event written to trigger sync
    pub fn start(
        session_id: String,
        chain_seed: String,
        initial_seq: u64,
        initial_hash: String,
        on_event: Arc<dyn Fn(Event) -> AppResult<()> + Send + Sync + 'static>,
        on_summary: Arc<dyn Fn(EventSummary) + Send + Sync + 'static>,
        notify_sync: Arc<Notify>,
    ) -> Self {
        let (tx, mut rx) = mpsc::channel::<PipelineCmd>(1024);

        let throttle = Throttle::default_window();
        let session_start = std::time::Instant::now();
        let epoch = Uuid::now_v7().to_string();

        tokio::spawn(async move {
            let mut seq = initial_seq;
            let mut last_hash = if seq == 0 {
                chain_seed.clone()
            } else {
                initial_hash.clone()
            };

            loop {
                match rx.recv().await {
                    Some(PipelineCmd::Event(mut raw)) => {
                        // 1. Throttle / coalesce
                        if is_throttled_type(&raw.event_type) && !throttle.should_emit(&mut raw) {
                            continue;
                        }

                        // Bind monotonic time to the existing hashed payload, including the
                        // pipeline epoch so a restart cannot extend an open episode.
                        raw.mono_ms = session_start.elapsed().as_millis() as u64;
                        if let Some(payload) = raw.payload.as_object_mut() {
                            payload.insert("_clock".into(), serde_json::json!({
                                "epoch": epoch, "ms": raw.mono_ms,
                            }));
                        }
                        // 2. Assign id, seq, prev_hash, compute hash
                        seq += 1;
                        let id = Uuid::now_v7().to_string();
                        let prev_hash = last_hash.clone();
                        let prev_hash_rollback = prev_hash.clone(); // saved for rollback
                        let hash = compute_hash(
                            &prev_hash,
                            &id,
                            &session_id,
                            seq,
                            &raw.event_type,
                            raw.ts,
                            &raw.payload,
                        );
                        last_hash = hash.clone();

                        let event = Event {
                            id: id.clone(),
                            session_id: session_id.clone(),
                            seq,
                            event_type: raw.event_type.clone(),
                            source: raw.source,
                            severity: raw.severity,
                            ts: raw.ts,
                            mono_ms: raw.mono_ms,
                            payload: raw.payload,
                            prev_hash,
                            hash,
                        };

                        let summary = EventSummary {
                            seq: event.seq,
                            event_type: event.event_type.clone(),
                            severity: event.severity,
                            ts: event.ts,
                        };

                        // 3. Write to SQLite in spawn_blocking
                        let on_event_clone = Arc::clone(&on_event);
                        let event_clone = event.clone();
                        let result = tokio::task::spawn_blocking(move || {
                            on_event_clone(event_clone)
                        }).await;

                        match result {
                            Ok(Ok(())) => {
                                // 4. Emit summary to UI
                                on_summary(summary);
                                // 5. Notify sync service
                                notify_sync.notify_one();
                            }
                            Ok(Err(e)) => {
                                tracing::error!("Pipeline: failed to write event seq={}: {}", seq, e);
                                seq -= 1;
                                last_hash = prev_hash_rollback;
                            }
                            Err(e) => {
                                tracing::error!("Pipeline: spawn_blocking panic: {}", e);
                                seq -= 1;
                                last_hash = prev_hash_rollback;
                            }
                        }
                    }
                    Some(PipelineCmd::Shutdown(ack)) => {
                        if let Some(ack) = ack {
                            let _ = ack.send(());
                        }
                        break;
                    }
                    None => break,
                }
            }
            tracing::debug!("EventPipeline task stopped");
        });

        Self { tx }
    }

    /// Send a raw event to the pipeline. Non-blocking (try_send).
    /// Drops the event and logs if the channel is full.
    pub fn send(&self, event: RawEvent) {
        match self.tx.try_send(PipelineCmd::Event(event)) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Full(_)) => {
                tracing::warn!("EventPipeline: channel full, dropping event");
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {
                tracing::warn!("EventPipeline: channel closed");
            }
        }
    }

    /// Create a raw event sender channel whose messages are forwarded to the pipeline.
    pub fn raw_sender(&self) -> mpsc::Sender<RawEvent> {
        let (raw_tx, mut raw_rx) = mpsc::channel::<RawEvent>(512);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            while let Some(raw) = raw_rx.recv().await {
                if tx.send(PipelineCmd::Event(raw)).await.is_err() {
                    break;
                }
            }
        });
        raw_tx
    }

    pub fn stop(&self) {
        let _ = self.tx.try_send(PipelineCmd::Shutdown(None));
    }

    pub async fn stop_and_wait(&self) -> AppResult<()> {
        let (ack_tx, ack_rx) = oneshot::channel();
        self.tx
            .send(PipelineCmd::Shutdown(Some(ack_tx)))
            .await
            .map_err(|e| crate::error::AppError::Internal(e.to_string()))?;
        ack_rx
            .await
            .map_err(|e| crate::error::AppError::Internal(e.to_string()))
    }
}

/// Helper: get current epoch ms
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
