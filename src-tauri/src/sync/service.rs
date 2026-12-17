use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager};
use tokio::sync::{Mutex, Notify, watch};
use tokio_util::sync::CancellationToken;

use super::http::HttpFallback;
use super::protocol::{SyncConnection, SyncStatus};
use crate::{app_state::AppState, error::{AppError, AppResult}, store::outbox};

pub struct SyncService {
    pub evidence_stop: CancellationToken,
    stop: CancellationToken,
    task: Option<tauri::async_runtime::JoinHandle<()>>,
    status: watch::Receiver<SyncStatus>,
    status_tx: watch::Sender<SyncStatus>,
}

impl SyncService {
    pub fn new() -> Self {
        let (status_tx, status) = watch::channel(SyncStatus {
            connection: SyncConnection::Connecting,
            pending: 0,
            last_ack_at: None,
            last_error: None,
        });
        Self { evidence_stop: CancellationToken::new(), stop: CancellationToken::new(), task: None, status, status_tx }
    }

    pub fn current_status(&self) -> SyncStatus {
        self.status.borrow().clone()
    }

    pub fn stop(&self) {
        self.stop.cancel();
    }

    pub async fn stop_and_wait(&mut self) -> AppResult<()> {
        self.stop();
        if let Some(task) = self.task.take() {
            task.await.map_err(|error| AppError::Internal(error.to_string()))?;
        }
        Ok(())
    }

    pub fn start(
        &mut self,
        http: HttpFallback,
        session_id: String,
        db: Arc<Mutex<rusqlite::Connection>>,
        notify: Arc<Notify>,
        app: tauri::AppHandle,
        interval_ms: u64,
    ) {
        self.evidence_stop = http.evidence_stop.clone();
        let stop = self.stop.clone();
        let status_tx = self.status_tx.clone();
        self.task = Some(tauri::async_runtime::spawn(async move {
            let mut heartbeat = tokio::time::interval(Duration::from_millis(interval_ms.clamp(500, 10_000)));
            heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            let mut acked = Vec::new();
            loop {
                let tick = tokio::select! {
                    biased;
                    _ = stop.cancelled() => break,
                    _ = heartbeat.tick() => true,
                    _ = notify.notified() => false,
                };
                let state = app.state::<AppState>();
                let Some(local_state) = state.session_manager.state_for(&session_id).await else { break };
                let result = async {
                    if tick {
                        let reply = tokio::select! {
                            _ = stop.cancelled() => return Ok(()),
                            response = http.heartbeat(local_state.as_db_str(), &acked) => response?,
                        };
                        acked = reply.messages.into_iter().filter_map(|message| {
                            let level = if message.level == "warn" { "warning" } else { "info" };
                            app.emit("hud-notice", serde_json::json!({
                                "id": message.id, "text": message.text, "level": level,
                            })).ok().map(|_| message.id)
                        }).collect();
                        if reply.end {
                            let reason = if reply.admission.as_deref() == Some("blocked") { "blocked" } else { "teacher_end" };
                            let app = app.clone();
                            let session_id = session_id.clone();
                            tauri::async_runtime::spawn(async move {
                                let state = app.state::<AppState>();
                                if state.session_manager.state_for(&session_id).await.is_some() {
                                    if let Err(error) = crate::commands::session::perform_finish_for(&app, reason, Some(&session_id)).await {
                                        tracing::warn!(%error, "Dashboard finish failed");
                                    }
                                }
                            });
                            return Ok(());
                        }
                        if let Some(policy) = reply.policy {
                            if let Some(enabled) = state.session_manager.update_waiting_policy(&session_id, &policy).await? {
                                let _ = app.emit_to("main", "webcam-policy-changed", enabled);
                                return Ok(());
                            }
                        }
                        if reply.start && local_state == crate::session::state::SessionState::Ready {
                            if let Err(error) = crate::commands::session::perform_start(&app, &session_id, reply.exam_url).await {
                                tracing::warn!(%error, "Dashboard start failed");
                            }
                        }
                    }

                    // Limit each flush so a backlog cannot delay heartbeat and control messages indefinitely.
                    let events = outbox::fetch_pending(&*db.lock().await, &session_id, 25)?;
                    if !events.is_empty() {
                        let up_to = tokio::select! {
                            _ = stop.cancelled() => return Ok(()),
                            response = http.send_events(&events) => response?,
                        };
                        outbox::mark_sent(&*db.lock().await, &session_id, up_to)?;
                    }
                    Ok::<(), AppError>(())
                }.await;
                let pending = outbox::count_pending(&*db.lock().await, &session_id).unwrap_or(0) as u64;
                let status = SyncStatus {
                    connection: if result.is_ok() { SyncConnection::Online } else { SyncConnection::Offline },
                    pending,
                    last_ack_at: if result.is_ok() { Some(crate::events::pipeline::now_ms()) } else { None },
                    last_error: result.err().map(|error| error.to_string()),
                };
                status_tx.send_replace(status.clone());
                let _ = app.emit("sync-status", status);
            }
        }));
    }
}
