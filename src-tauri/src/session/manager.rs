// Session lifecycle manager
// Coordinates: state machine, DB persistence, EventPipeline, SyncService

use std::sync::Arc;
use tokio::sync::{Mutex, Notify};
use serde::{Deserialize, Serialize};
use tauri::Emitter;
use ts_rs::TS;

use crate::config::AppConfig;
use crate::error::{AppError, AppResult};
use crate::events::pipeline::{EventPipeline, now_ms};
use crate::store::db;
use crate::store::session_repo::{self, RecoveryInfo, SessionRow, SessionSnapshot};
use crate::sync::http::HttpFallback;
use crate::sync::protocol::{SyncConnection, SyncStatus};
use crate::sync::service::SyncService;
use super::policy::Policy;
use super::preflight::PreflightReport;
use super::state::SessionState;

/// Info returned from join (sent to UI)
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct SessionInfo {
    pub session_id: String,
    pub exam_title: String,
    pub student_name: String,
    pub exam_url: String,
    pub starts_at_ms: u64,
    pub ends_at_ms: u64,
    pub server_time_ms: u64,
    pub clock_offset_ms: i64,
    pub heartbeat_interval_ms: u64,
}

/// Active session context (held in memory while session is live)
#[allow(dead_code)]
struct ActiveSession {
    pub session_id: String,
    pub token: String,
    pub exam_url: String,
    pub policy: Policy,
    pub state: SessionState,
    pub pipeline: EventPipeline,
    pub sync: SyncService,
    pub db_conn: Arc<Mutex<rusqlite::Connection>>,
    pub notify_sync: Arc<Notify>,
    pub monitors: Option<crate::monitors::ActiveMonitors>,
    pub monitor_cancel: Option<tokio_util::sync::CancellationToken>,
}

/// Extracted context handed from `begin_finish` to `complete_finish` after windows close
pub struct PendingFinish {
    session_id: String,
    token: String,
    pipeline: EventPipeline,
    sync: SyncService,
    db_conn: Arc<Mutex<rusqlite::Connection>>,
    reason: String,
    ended_at_ms: u64,
}

/// The session manager. One per app instance.
pub struct SessionManager {
    active: Mutex<Option<ActiveSession>>,
    finish_lock: Mutex<()>,
    last_sync_status: std::sync::Mutex<SyncStatus>,
    data_dir: std::path::PathBuf,
    config: AppConfig,
}

impl SessionManager {
    pub fn new(config: AppConfig, data_dir: std::path::PathBuf) -> Self {
        Self {
            active: Mutex::new(None),
            finish_lock: Mutex::new(()),
            last_sync_status: std::sync::Mutex::new(SyncStatus {
                connection: SyncConnection::Offline,
                pending: 0,
                last_ack_at: None,
                last_error: None,
            }),
            data_dir,
            config,
        }
    }

    /// Join a session using an exam code.
    /// Calls POST /api/v1/sessions/join
    pub async fn join(
        &self,
        exam_code: String,
        student_name: String,
        student_id: String,
        app_handle: tauri::AppHandle,
    ) -> AppResult<SessionInfo> {
        use sha2::{Digest, Sha256};
        let machine_source = format!(
            "{}:{}",
            std::env::var("COMPUTERNAME").unwrap_or_else(|_| "unknown-computer".into()),
            std::env::var("USERNAME").unwrap_or_else(|_| "unknown-user".into()),
        );
        let mut hasher = Sha256::new();
        hasher.update(machine_source.as_bytes());
        let machine_id = format!("{:x}", hasher.finalize());

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| AppError::Network(e.to_string()))?;

        let url = format!("{}/api/v1/sessions/join", self.config.server_base_url);
        let body = serde_json::json!({
            "code": exam_code,
            "student_name": student_name,
            "student_id": student_id,
            "device": {
                "machine_id": machine_id,
                "os": std::env::consts::OS,
                "os_build": std::env::var("OS").unwrap_or_default(),
                "app_version": env!("CARGO_PKG_VERSION"),
                "dev_mode": cfg!(debug_assertions),
                "locale": "vi-VN",
            },
        });

        let resp = client
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::Network(e.to_string()))?;

        let status = resp.status();
        if !status.is_success() {
            let json = resp.json::<serde_json::Value>().await.unwrap_or_default();
            let code = json["error"]["code"].as_str().unwrap_or("");
            let message = json["error"]["message"].as_str();
            return match code {
                "INVALID_CODE" => Err(AppError::InvalidCode),
                "SESSION_EXPIRED" => Err(AppError::Server("SESSION_EXPIRED".into())),
                "SESSION_ENDED" => Err(AppError::Server("SESSION_ENDED".into())),
                "ACTIVE_ON_OTHER_DEVICE" => Err(AppError::Server("ACTIVE_ON_OTHER_DEVICE".into())),
                "VALIDATION" => Err(AppError::Validation(
                    message.unwrap_or("Thông tin không hợp lệ").to_string(),
                )),
                "UNAUTHORIZED" => Err(AppError::Unauthorized),
                "ALREADY_JOINED" => Err(AppError::Server("ALREADY_JOINED".into())),
                _ if status.as_u16() == 404 => Err(AppError::NotFound(
                    message.unwrap_or("Exam code not found").to_string(),
                )),
                _ => Err(AppError::Server(
                    message.unwrap_or("Server error").to_string(),
                )),
            };
        }

        let json: serde_json::Value = resp.json().await
            .map_err(|e| AppError::Network(e.to_string()))?;

        let session_id = json["session_id"].as_str().unwrap_or("").to_string();
        let token = json["token"].as_str().unwrap_or("").to_string();
        let exam_title = json["exam"]["title"].as_str().unwrap_or("").to_string();
        let exam_url = json["exam"]["url"].as_str().unwrap_or("").to_string();
        let student_name = json["student"]["name"].as_str()
            .unwrap_or(student_name.as_str())
            .to_string();
        let starts_at_ms = json["exam"]["starts_at"].as_u64();
        let starts_at_ms = starts_at_ms.unwrap_or(0);
        let ends_at_ms = json["exam"]["ends_at"].as_u64().unwrap_or(0);
        let server_time_ms = json["server_time_ms"].as_u64().unwrap_or(0);
        let heartbeat_interval_ms = json["heartbeat_interval_ms"].as_u64().unwrap_or(30_000);
        let ws_url = json["ws_url"].as_str().unwrap_or("").to_string();
        let chain_seed = json["chain_seed"].as_str()
            .unwrap_or("")
            .to_string();

        let local_time_ms = now_ms();
        let clock_offset_ms = server_time_ms as i64 - local_time_ms as i64;

        // Parse policy
        let policy = Policy::from_json(&json["policy"]);
        let policy_json = serde_json::to_string(&json["policy"]).unwrap_or_default();

        // Build exam/student JSON for storage
        let exam_json = serde_json::to_string(&json["exam"]).unwrap_or_default();
        let student_json = serde_json::json!({
            "id": student_id,
            "name": student_name,
        }).to_string();

        // Open (or create) the SQLite DB for this session
        let db_path = self.data_dir.join(format!("{}.db", session_id));
        let db_conn = {
            let db_path_clone = db_path.clone();
            tokio::task::spawn_blocking(move || db::open_db(&db_path_clone))
                .await
                .map_err(|e| AppError::Internal(e.to_string()))??
        };
        let db_conn = Arc::new(Mutex::new(db_conn));

        let ws_url = if ws_url.is_empty() {
            self.config.server_base_url
                .replace("https://", "wss://")
                .replace("http://", "ws://")
                + "/ws/v1"
        } else {
            ws_url
        };

        // Persist session to DB
        {
            let conn = db_conn.lock().await;
            session_repo::insert_session(&conn, &SessionRow {
                id: session_id.clone(),
                code: exam_code.clone(),
                token: token.clone(),
                server_base_url: self.config.server_base_url.clone(),
                ws_url: ws_url.clone(),
                chain_seed,
                exam_json,
                student_json,
                policy_json,
                state: SessionState::Joined.as_db_str().to_string(),
                clock_offset_ms,
                joined_at: local_time_ms as i64,
                started_at: None,
                ended_at: None,
                finish_reason: None,
                finish_synced: false,
                last_seq: 0,
                last_hash: session_id.clone(),
            })?;
        }

        let info = SessionInfo {
            session_id: session_id.clone(),
            exam_title,
            student_name,
            exam_url,
            starts_at_ms,
            ends_at_ms,
            server_time_ms,
            clock_offset_ms,
            heartbeat_interval_ms,
        };

        // Setup event pipeline
        let notify_sync = Arc::new(Notify::new());
        let db_for_pipeline = db_conn.clone();
        // Wire on_summary to emit "event-recorded" to the UI
        let app_handle_for_summary = app_handle.clone();
        let on_summary_cb = Arc::new(move |summary: crate::events::model::EventSummary| {
            tracing::debug!(
                seq = summary.seq,
                event_type = %summary.event_type,
                severity = ?summary.severity,
                ts = summary.ts,
                "Event recorded"
            );
            let _ = app_handle_for_summary.emit("event-recorded", serde_json::json!({
                "seq": summary.seq,
                "event_type": summary.event_type,
                "severity": format!("{:?}", summary.severity).to_lowercase(),
                "ts": summary.ts,
            }));
        });

        let pipeline = EventPipeline::start(
            session_id.clone(),
            session_id.clone(), // chain seed
            0,
            String::new(),
            Arc::new(move |event| {
                let mut conn = db_for_pipeline.blocking_lock();
                crate::store::outbox::insert_event_tx(&mut *conn, &event)
            }),
            on_summary_cb,
            notify_sync.clone(),
        );

        let sync = SyncService::new();

        let mut active = self.active.lock().await;
        *active = Some(ActiveSession {
            session_id,
            token,
            exam_url: info.exam_url.clone(),
            policy,
            state: SessionState::Joined,
            pipeline,
            sync,
            db_conn,
            notify_sync,
            monitors: None,
            monitor_cancel: None,
        });

        Ok(info)
    }

    /// Cancel the current session (from Joined or Ready state)
    pub async fn cancel(&self) -> AppResult<()> {
        let mut active = self.active.lock().await;
        if let Some(sess) = active.as_mut() {
            if !sess.state.can_transition_to(SessionState::Idle) {
                return Err(AppError::InvalidState(
                    format!("Cannot cancel from state {:?}", sess.state)
                ));
            }
            if let Some(cancel) = sess.monitor_cancel.take() {
                cancel.cancel();
            }
            if let Some(mut monitors) = sess.monitors.take() {
                monitors.stop_all();
            }
            sess.pipeline.stop();
            sess.sync.stop();
        }
        *active = None;
        Ok(())
    }

    /// Run preflight checks and transition to Ready
    pub async fn run_preflight(
        &self,
        dev_mode: bool,
        on_progress: impl Fn(&str, bool, Option<&str>) + Send + 'static,
    ) -> AppResult<PreflightReport> {
        {
            let active = self.active.lock().await;
            let sess = active.as_ref().ok_or(AppError::InvalidState("No active session".into()))?;
            if sess.state != SessionState::Joined {
                return Err(AppError::InvalidState(
                    format!("Expected Joined, got {:?}", sess.state)
                ));
            }
        }

        let report = super::preflight::run_preflight(dev_mode, on_progress).await;

        if report.all_passed {
            let mut active = self.active.lock().await;
            if let Some(sess) = active.as_mut() {
                sess.state = SessionState::Ready;
            }
        }

        Ok(report)
    }

    /// Start the exam session (transition Ready -> InProgress), returns exam_url
    pub async fn start(&self) -> AppResult<String> {
        let mut active = self.active.lock().await;
        let sess = active.as_mut().ok_or(AppError::InvalidState("No active session".into()))?;
        if !sess.state.can_transition_to(SessionState::InProgress) {
            return Err(AppError::InvalidState(
                format!("Cannot start from state {:?}", sess.state)
            ));
        }
        sess.state = SessionState::InProgress;
        let now = crate::events::pipeline::now_ms() as i64;

        // 1. Update session state in DB
        {
            let conn = sess.db_conn.lock().await;
            conn.execute(
                "UPDATE session SET state = ?1, started_at = ?2 WHERE id = ?3",
                rusqlite::params![
                    SessionState::InProgress.as_db_str(),
                    now,
                    sess.session_id,
                ],
            )?;
        }

        // 2. Start SyncService
        let sync_cfg = crate::sync::service::SyncConfig {
            base_url: self.config.server_base_url.clone(),
            ws_url: self.config.server_base_url
                .replace("https://", "wss://")
                .replace("http://", "ws://") + "/ws/v1",
            session_id: sess.session_id.clone(),
            token: sess.token.clone(),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            heartbeat_interval_ms: 5000,
        };
        sess.sync.start(
            sync_cfg,
            sess.db_conn.clone(),
            sess.notify_sync.clone(),
            |_cmd| {},
        );

        // 3. Start OS Monitors
        let cancel = tokio_util::sync::CancellationToken::new();
        let monitor_ctx = crate::monitors::MonitorCtx::new(
            sess.pipeline.raw_sender(),
            cancel.clone(),
            AppConfig::is_dev_mode(),
            Arc::new(sess.policy.clone()),
        );
        let monitors = crate::monitors::start_all_monitors(monitor_ctx);
        sess.monitors = Some(monitors);
        sess.monitor_cancel = Some(cancel);

        // 4. Emit EXAM_STARTED event
        sess.pipeline.send(crate::events::model::RawEvent::new(
            crate::events::catalog::EXAM_STARTED,
            crate::events::model::EventSource::App,
            crate::events::model::Severity::Info,
            serde_json::json!({}),
            None,
        ));

        let exam_url = sess.exam_url.clone();
        tracing::info!(session_id = %sess.session_id, url = %exam_url, "Exam session started");
        Ok(exam_url)
    }

    /// Phase A of finishing a session: stops monitors, records `SESSION_ENDED`,
    /// updates SQLite to `FINISHING`, and removes the session from `self.active`
    /// so UI windows can close immediately without waiting on network I/O.
    pub async fn begin_finish(&self, reason: &str) -> AppResult<PendingFinish> {
        let mut active = self.active.lock().await;
        let mut sess = active
            .take()
            .ok_or_else(|| AppError::InvalidState("No active session".into()))?;

        if !sess.state.can_transition_to(SessionState::Finishing)
            && !matches!(sess.state, SessionState::Joined | SessionState::Ready)
        {
            let state = sess.state;
            *active = Some(sess);
            return Err(AppError::InvalidState(format!(
                "Cannot finish from state {:?}",
                state
            )));
        }

        // Stop monitors immediately
        if let Some(cancel) = sess.monitor_cancel.take() {
            cancel.cancel();
        }
        if let Some(mut monitors) = sess.monitors.take() {
            monitors.stop_all();
        }

        // Emit SESSION_ENDED event
        sess.pipeline.send(crate::events::model::RawEvent::new(
            crate::events::catalog::SESSION_ENDED,
            crate::events::model::EventSource::App,
            crate::events::model::Severity::Info,
            serde_json::json!({ "reason": reason }),
            None,
        ));

        let ended_at_ms = now_ms();
        {
            let conn = sess.db_conn.lock().await;
            session_repo::update_session_ended(
                &conn,
                &sess.session_id,
                ended_at_ms as i64,
                reason,
            )?;
        }

        tracing::info!(session_id = %sess.session_id, reason = reason, "Exam session finishing");
        Ok(PendingFinish {
            session_id: sess.session_id,
            token: sess.token,
            pipeline: sess.pipeline,
            sync: sess.sync,
            db_conn: sess.db_conn,
            reason: reason.to_string(),
            ended_at_ms,
        })
    }

    /// Phase B of finishing a session: flush pipeline + outbox (up to 15s),
    /// call `POST /api/v1/sessions/{id}/finish`, mark `FINISHED` in SQLite,
    /// and emit final `sync-status` + `session-state` events.
    pub async fn complete_finish(
        &self,
        pending: PendingFinish,
        app_handle: Option<&tauri::AppHandle>,
    ) {
        let _guard = self.finish_lock.lock().await;
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(15),
            self.flush_and_finish_inner(&pending),
        )
        .await;

        let (synced, pending_count, last_error) = match result {
            Ok(Ok(())) => (true, 0u64, None),
            Ok(Err(e)) => {
                tracing::warn!(session_id = %pending.session_id, error = %e, "Session finish sync incomplete");
                let count = {
                    let conn = pending.db_conn.lock().await;
                    crate::store::outbox::count_pending(&conn, &pending.session_id).unwrap_or(0)
                };
                (false, count, Some(e.to_string()))
            }
            Err(_) => {
                tracing::warn!(session_id = %pending.session_id, "Session finish sync timed out after 15s");
                let count = {
                    let conn = pending.db_conn.lock().await;
                    crate::store::outbox::count_pending(&conn, &pending.session_id).unwrap_or(0)
                };
                (false, count, Some("Sync timeout".into()))
            }
        };

        {
            let conn = pending.db_conn.lock().await;
            if let Err(e) = session_repo::update_session_finished(&conn, &pending.session_id, synced) {
                tracing::error!(session_id = %pending.session_id, error = %e, "Failed to update session state to FINISHED");
            }
        }

        let status = SyncStatus {
            connection: if synced {
                SyncConnection::Online
            } else {
                SyncConnection::Offline
            },
            pending: pending_count,
            last_ack_at: if synced { Some(now_ms()) } else { None },
            last_error,
        };
        if let Ok(mut guard) = self.last_sync_status.lock() {
            *guard = status.clone();
        }

        if let Some(app) = app_handle {
            let _ = app.emit("sync-status", &status);
            let _ = app.emit("session-state", serde_json::json!({ "state": "FINISHED" }));
        }

        tracing::info!(
            session_id = %pending.session_id,
            finish_synced = synced,
            pending = pending_count,
            "Exam session finished"
        );
    }

    async fn flush_and_finish_inner(&self, pending: &PendingFinish) -> AppResult<()> {
        pending.pipeline.stop_and_wait().await?;
        pending.sync.stop_and_wait().await?;

        let (last_seq, mut pending_events) = {
            let conn = pending.db_conn.lock().await;
            let last_seq = conn.query_row(
                "SELECT last_seq FROM session WHERE id = ?1",
                [&pending.session_id],
                |row| row.get::<_, i64>(0),
            )? as u64;
            let events = crate::store::outbox::fetch_pending(&conn, &pending.session_id, 50)?;
            (last_seq, events)
        };

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .map_err(|e| AppError::Network(e.to_string()))?;
        let http = HttpFallback::new(
            client,
            self.config.server_base_url.clone(),
            pending.token.clone(),
            pending.session_id.clone(),
        );

        while !pending_events.is_empty() {
            let up_to_seq = http.send_events(&pending_events).await?;
            let marked = {
                let conn = pending.db_conn.lock().await;
                let marked = crate::store::outbox::mark_sent(&conn, &pending.session_id, up_to_seq)?;
                pending_events = crate::store::outbox::fetch_pending(&conn, &pending.session_id, 50)?;
                marked
            };
            if marked == 0 && !pending_events.is_empty() {
                return Err(AppError::Server("Session sync made no progress".into()));
            }
        }

        http.finish(&pending.reason, last_seq, pending.ended_at_ms).await?;
        Ok(())
    }

    /// Finish the exam session end-to-end (convenience wrapper).
    pub async fn finish(&self) -> AppResult<()> {
        let pending = self.begin_finish("student_finish").await?;
        self.complete_finish(pending, None).await;
        Ok(())
    }

    /// Finish any active server session before the application exits.
    pub async fn shutdown(&self) -> AppResult<()> {
        // Wait for any in-flight `complete_finish` call first.
        let _finish_wait = self.finish_lock.lock().await;
        drop(_finish_wait);

        let Some(mut sess) = self.active.lock().await.take() else {
            return Ok(());
        };
        let finish_reason = if sess.state == SessionState::Finishing {
            "student_finish"
        } else {
            "app_closed"
        };

        if let Some(cancel) = sess.monitor_cancel.take() {
            cancel.cancel();
        }
        if let Some(mut monitors) = sess.monitors.take() {
            monitors.stop_all();
        }

        if sess.state == SessionState::InProgress {
            sess.pipeline.send(crate::events::model::RawEvent::new(
                crate::events::catalog::SESSION_ENDED,
                crate::events::model::EventSource::App,
                crate::events::model::Severity::Info,
                serde_json::json!({ "reason": finish_reason }),
                None,
            ));
        }

        let ended_at_ms = now_ms();
        {
            let conn = sess.db_conn.lock().await;
            session_repo::update_session_ended(
                &conn,
                &sess.session_id,
                ended_at_ms as i64,
                finish_reason,
            )?;
        }

        let pending = PendingFinish {
            session_id: sess.session_id,
            token: sess.token,
            pipeline: sess.pipeline,
            sync: sess.sync,
            db_conn: sess.db_conn,
            reason: finish_reason.to_string(),
            ended_at_ms,
        };
        self.flush_and_finish_inner(&pending).await?;
        {
            let conn = pending.db_conn.lock().await;
            session_repo::update_session_finished(&conn, &pending.session_id, true)?;
        }

        tracing::info!(
            session_id = %pending.session_id,
            "Session finished during application shutdown"
        );
        Ok(())
    }

    /// Get current session state
    pub async fn get_state(&self) -> Option<SessionState> {
        let active = self.active.lock().await;
        active.as_ref().map(|s| s.state)
    }

    /// Get snapshot of the currently active session (used by HUD & Summary)
    pub async fn get_snapshot(&self) -> AppResult<Option<SessionSnapshot>> {
        let (db_conn, session_id) = {
            let active = self.active.lock().await;
            match active.as_ref() {
                Some(s) => (s.db_conn.clone(), s.session_id.clone()),
                None => return Ok(None),
            }
        };
        let conn = db_conn.lock().await;
        Ok(session_repo::get_session_by_id(&conn, &session_id)?.map(|r| r.to_snapshot()))
    }

    /// Get recovery info if a session was interrupted (looks at all DB files in data_dir)
    pub async fn get_recovery(&self) -> AppResult<Option<RecoveryInfo>> {
        let data_dir = self.data_dir.clone();
        tokio::task::spawn_blocking(move || -> AppResult<Option<RecoveryInfo>> {
            let entries = std::fs::read_dir(&data_dir)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("db") {
                    if let Ok(conn) = db::open_db(&path) {
                        if let Ok(Some(row)) = session_repo::get_active_session(&conn) {
                            if matches!(row.state.as_str(), "IN_PROGRESS" | "FINISHING") {
                                let pending = crate::store::outbox::count_pending(&conn, &row.id)
                                    .unwrap_or(0);
                                return Ok(Some(RecoveryInfo {
                                    session_id: row.id,
                                    exam_title: serde_json::from_str::<serde_json::Value>(&row.exam_json)
                                        .ok()
                                        .and_then(|v| v["title"].as_str().map(|s| s.to_string()))
                                        .unwrap_or_default(),
                                    joined_at: row.joined_at,
                                    state: row.state,
                                    unsynced_events: pending,
                                }));
                            }
                        }
                    }
                }
            }
            Ok(None)
        })
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    }

    /// Resume a previously interrupted session (M8)
    pub async fn resume(&self) -> AppResult<()> {
        Err(AppError::Internal("Recovery not yet implemented".into()))
    }

    /// Discard a recovery-candidate session
    pub async fn discard_recovery(&self) -> AppResult<()> {
        Ok(())
    }

    /// Verify emergency exit code against session policy SHA-256 hash
    pub async fn check_emergency_exit(&self, code: &str) -> bool {
        let active = self.active.lock().await;
        if let Some(sess) = active.as_ref() {
            if let Some(expected_hash) = &sess.policy.emergency_exit_code_sha256 {
                use sha2::{Digest, Sha256};
                let mut hasher = Sha256::new();
                hasher.update(code.trim().as_bytes());
                let result = hex::encode(hasher.finalize());
                return result.eq_ignore_ascii_case(expected_hash);
            }
        }
        false
    }

    /// Get current sync status
    pub async fn get_sync_status(&self) -> crate::sync::protocol::SyncStatus {
        let active = self.active.lock().await;
        if let Some(sess) = active.as_ref() {
            sess.sync.current_status()
        } else if let Ok(guard) = self.last_sync_status.lock() {
            guard.clone()
        } else {
            crate::sync::protocol::SyncStatus {
                connection: crate::sync::protocol::SyncConnection::Offline,
                pending: 0,
                last_ack_at: None,
                last_error: None,
            }
        }
    }

    /// Trigger sync immediately
    pub async fn trigger_sync(&self) {
        let active = self.active.lock().await;
        if let Some(sess) = active.as_ref() {
            sess.notify_sync.notify_one();
        }
    }

    /// List recent event summaries (Dev Mode)
    pub async fn list_recent_events(&self, limit: usize) -> AppResult<Vec<crate::events::model::EventSummary>> {
        let (db_conn, session_id) = {
            let active = self.active.lock().await;
            match active.as_ref() {
                Some(s) => (s.db_conn.clone(), s.session_id.clone()),
                None => return Ok(vec![]),
            }
        };
        let conn = db_conn.lock().await;
        crate::store::outbox::list_recent_summaries(&conn, &session_id, limit)
    }

    /// Get the current session's policy (for exam window creation)
    pub async fn get_policy(&self) -> Policy {
        let active = self.active.lock().await;
        active.as_ref()
            .map(|s| s.policy.clone())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::model::EventSummary;

    #[tokio::test]
    async fn test_begin_finish_clears_active_session_and_marks_db() {
        let tmp_dir = std::env::temp_dir().join(format!("proctor_mgr_test_{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let db_path = tmp_dir.join("sess-1.db");
        let conn = db::open_db(&db_path).unwrap();
        session_repo::insert_session(
            &conn,
            &SessionRow {
                id: "sess-1".into(),
                code: "DEMO-1234".into(),
                token: "tok".into(),
                server_base_url: "http://127.0.0.1:8787".into(),
                ws_url: "ws://127.0.0.1:8787/ws/v1".into(),
                chain_seed: "seed".into(),
                exam_json: r#"{"title":"Test","url":"http://127.0.0.1:8787/demo-exam"}"#.into(),
                student_json: r#"{"id":"1","name":"Tester"}"#.into(),
                policy_json: "{}".into(),
                state: SessionState::InProgress.as_db_str().into(),
                clock_offset_ms: 0,
                joined_at: 1000,
                started_at: Some(2000),
                ended_at: None,
                finish_reason: None,
                finish_synced: false,
                last_seq: 0,
                last_hash: "seed".into(),
            },
        )
        .unwrap();

        let db_conn = Arc::new(Mutex::new(conn));
        let notify_sync = Arc::new(Notify::new());
        let db_for_pipe = db_conn.clone();
        let pipeline = EventPipeline::start(
            "sess-1".into(),
            "seed".into(),
            0,
            String::new(),
            Arc::new(move |ev| {
                let mut c = db_for_pipe.blocking_lock();
                crate::store::outbox::insert_event_tx(&mut c, &ev)
            }),
            Arc::new(|_: EventSummary| {}),
            notify_sync.clone(),
        );

        let mgr = SessionManager::new(AppConfig::default(), tmp_dir.clone());
        {
            let mut active = mgr.active.lock().await;
            *active = Some(ActiveSession {
                session_id: "sess-1".into(),
                token: "tok".into(),
                exam_url: "http://127.0.0.1:8787/demo-exam".into(),
                policy: Policy::default(),
                state: SessionState::InProgress,
                pipeline,
                sync: SyncService::new(),
                db_conn: db_conn.clone(),
                notify_sync,
                monitors: None,
                monitor_cancel: None,
            });
        }

        assert_eq!(mgr.get_state().await, Some(SessionState::InProgress));
        assert!(mgr.get_snapshot().await.unwrap().is_some());

        let pending = mgr.begin_finish("student_finish").await.unwrap();
        assert_eq!(mgr.get_state().await, None);
        assert!(mgr.get_snapshot().await.unwrap().is_none());

        pending.pipeline.stop_and_wait().await.unwrap();
        pending.sync.stop_and_wait().await.unwrap();

        let conn_guard = db_conn.lock().await;
        let row = session_repo::get_session_by_id(&conn_guard, "sess-1").unwrap().unwrap();
        assert_eq!(row.state, "FINISHING");
        assert_eq!(row.finish_reason.as_deref(), Some("student_finish"));
        drop(conn_guard);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
