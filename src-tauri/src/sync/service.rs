// SyncService orchestrates WebSocket and HTTP fallback.
// Runs as a tokio task from Joined until Finished + outbox empty.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tokio::sync::{mpsc, Mutex, Notify};

use super::{
    backoff::Backoff,
    protocol::{ServerCommand, SyncConnection, SyncStatus},
};
use crate::error::AppResult;
use crate::store::outbox;

pub struct SyncConfig {
    pub base_url: String,
    pub ws_url: String,
    pub token: String,
    pub session_id: String,
    pub app_version: String,
    pub heartbeat_interval_ms: u64,
}

pub struct SyncService {
    shutdown: Arc<AtomicBool>,
    shutdown_notify: Arc<Notify>,
    task: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
    command_rx: Arc<Mutex<mpsc::Receiver<ServerCommand>>>,
    command_tx: mpsc::Sender<ServerCommand>,
    status_tx: tokio::sync::watch::Sender<SyncStatus>,
    pub status_rx: tokio::sync::watch::Receiver<SyncStatus>,
}

impl SyncService {
    pub fn new() -> Self {
        let (command_tx, command_rx) = mpsc::channel(64);
        let (status_tx, status_rx) = tokio::sync::watch::channel(SyncStatus {
            connection: SyncConnection::Offline,
            pending: 0,
            last_ack_at: None,
            last_error: None,
        });

        Self {
            shutdown: Arc::new(AtomicBool::new(false)),
            shutdown_notify: Arc::new(Notify::new()),
            task: std::sync::Mutex::new(None),
            command_rx: Arc::new(Mutex::new(command_rx)),
            command_tx,
            status_tx,
            status_rx,
        }
    }

    pub fn command_sender(&self) -> mpsc::Sender<ServerCommand> {
        self.command_tx.clone()
    }

    pub fn current_status(&self) -> SyncStatus {
        self.status_rx.borrow().clone()
    }

    pub fn stop(&self) {
        self.shutdown.store(true, Ordering::Release);
        self.shutdown_notify.notify_one();
    }

    pub async fn stop_and_wait(&self) -> AppResult<()> {
        self.stop();
        let task = self
            .task
            .lock()
            .map_err(|e| crate::error::AppError::Internal(e.to_string()))?
            .take();
        if let Some(task) = task {
            task.await
                .map_err(|e| crate::error::AppError::Internal(e.to_string()))?;
        }
        Ok(())
    }

    /// Start the sync loop.
    pub fn start(
        &self,
        config: SyncConfig,
        db_conn: Arc<Mutex<rusqlite::Connection>>,
        notify: Arc<Notify>,
        _on_command: impl Fn(ServerCommand) + Send + Sync + 'static,
    ) {
        let shutdown = self.shutdown.clone();
        let shutdown_notify = self.shutdown_notify.clone();
        let status_tx = self.status_tx.clone();
        let command_rx = self.command_rx.clone();

        let task = tokio::spawn(async move {
            let client = match reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
            {
                Ok(c) => c,
                Err(e) => {
                    tracing::error!("Failed to build HTTP client: {}", e);
                    return;
                }
            };

            let mut backoff = Backoff::new();
            let mut ws_fail_count = 0u32;
            const HTTP_FALLBACK_AFTER: u32 = 3;

            loop {
                if shutdown.load(Ordering::Acquire) {
                    break;
                }

                let pending = {
                    let conn = db_conn.lock().await;
                    outbox::count_pending(&conn, &config.session_id).unwrap_or(0)
                };

                let _ = status_tx.send(SyncStatus {
                    connection: SyncConnection::Connecting,
                    pending,
                    last_ack_at: None,
                    last_error: None,
                });

                if ws_fail_count < HTTP_FALLBACK_AFTER {
                    match try_ws_sync(&config, &db_conn, &notify, &shutdown, &shutdown_notify, &status_tx, &command_rx).await {
                        Ok(_) => {
                            backoff.reset();
                            ws_fail_count = 0;
                        }
                        Err(e) => {
                            tracing::warn!("WS sync failed: {}", e);
                            ws_fail_count += 1;
                            let _ = status_tx.send(SyncStatus {
                                connection: SyncConnection::Offline,
                                pending,
                                last_ack_at: None,
                                last_error: Some(e.to_string()),
                            });
                        }
                    }
                } else {
                    let http = crate::sync::http::HttpFallback::new(
                        client.clone(),
                        config.base_url.clone(),
                        config.token.clone(),
                        config.session_id.clone(),
                    );

                    if http.health_check().await {
                        match try_http_sync(&http, &config.session_id, &db_conn, &notify, &shutdown, &shutdown_notify, &status_tx).await {
                            Ok(_) => {
                                backoff.reset();
                                ws_fail_count = 0;
                            }
                            Err(e) => {
                                tracing::warn!("HTTP fallback sync failed: {}", e);
                            }
                        }
                    }
                }

                let delay = backoff.next();
                tokio::select! {
                    _ = tokio::time::sleep(delay) => {}
                    _ = shutdown_notify.notified() => break,
                    _ = notify.notified() => {
                        backoff.reset();
                    }
                }
            }

            tracing::debug!("SyncService stopped");
        });
        match self.task.lock() {
            Ok(mut current_task) => *current_task = Some(task),
            Err(error) => {
                tracing::error!(%error, "Failed to retain sync task handle");
            }
        }
    }
}

async fn try_ws_sync(
    _config: &SyncConfig,
    _db_conn: &Arc<Mutex<rusqlite::Connection>>,
    _notify: &Arc<Notify>,
    shutdown: &Arc<AtomicBool>,
    shutdown_notify: &Arc<Notify>,
    _status_tx: &tokio::sync::watch::Sender<SyncStatus>,
    _command_rx: &Arc<Mutex<mpsc::Receiver<ServerCommand>>>,
) -> AppResult<()> {
    tokio::select! {
        _ = tokio::time::sleep(std::time::Duration::from_secs(5)) => {
            if shutdown.load(std::sync::atomic::Ordering::Acquire) { return Ok(()); }
            Err(crate::error::AppError::Network("WS not yet implemented".into()))
        }
        _ = shutdown_notify.notified() => Ok(())
    }
}

async fn try_http_sync(
    http: &crate::sync::http::HttpFallback,
    session_id: &str,
    db_conn: &Arc<Mutex<rusqlite::Connection>>,
    _notify: &Arc<Notify>,
    _shutdown: &Arc<AtomicBool>,
    shutdown_notify: &Arc<Notify>,
    status_tx: &tokio::sync::watch::Sender<SyncStatus>,
) -> AppResult<()> {
    use crate::store::outbox;

    let _ = status_tx.send(SyncStatus {
        connection: SyncConnection::HttpFallback,
        pending: 0,
        last_ack_at: None,
        last_error: None,
    });

    // Flush pending events in batches of 50
    loop {
        let events = {
            let conn = db_conn.lock().await;
            outbox::fetch_pending(&conn, session_id, 50).unwrap_or_default()
        };

        if events.is_empty() {
            tracing::debug!(session_id = %session_id, "HTTP sync: outbox empty");
            break;
        }

        let count = events.len();
        tracing::info!(session_id = %session_id, count = count, "HTTP sync: flushing pending events");

        match http.send_events(&events).await {
            Ok(up_to_seq) => {
                let (marked, pending_now) = {
                    let conn = db_conn.lock().await;
                    let m = outbox::mark_sent(&conn, session_id, up_to_seq).unwrap_or(0);
                    let p = outbox::count_pending(&conn, session_id).unwrap_or(0);
                    (m, p)
                };
                tracing::info!(
                    session_id = %session_id,
                    up_to_seq = up_to_seq,
                    marked = marked,
                    pending_remaining = pending_now,
                    "HTTP sync: events accepted"
                );
                let _ = status_tx.send(SyncStatus {
                    connection: SyncConnection::HttpFallback,
                    pending: pending_now,
                    last_ack_at: Some(crate::events::pipeline::now_ms()),
                    last_error: None,
                });
                if count < 50 {
                    break; // flushed all
                }
            }
            Err(e) => {
                tracing::warn!(session_id = %session_id, error = %e, "HTTP sync: send_events failed");
                let _ = status_tx.send(SyncStatus {
                    connection: SyncConnection::Offline,
                    pending: count as u64,
                    last_ack_at: None,
                    last_error: Some(e.to_string()),
                });
                return Err(e);
            }
        }
    }

    tokio::select! {
        _ = tokio::time::sleep(std::time::Duration::from_secs(5)) => Ok(()),
        _ = shutdown_notify.notified() => Ok(())
    }
}
