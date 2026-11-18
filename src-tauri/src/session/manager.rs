// Session lifecycle manager
// Coordinates: state machine, DB persistence, EventPipeline, SyncService

use std::sync::Arc;
use tokio::sync::{Mutex, Notify};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::config::AppConfig;
use crate::error::{AppError, AppResult};
use crate::events::pipeline::{EventPipeline, now_ms};
use crate::store::db;
use crate::store::session_repo::{self, RecoveryInfo, SessionRow};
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
    pub policy: Policy,
    pub state: SessionState,
    pub pipeline: EventPipeline,
    pub sync: SyncService,
    pub db_conn: Arc<Mutex<rusqlite::Connection>>,
    pub notify_sync: Arc<Notify>,
    pub monitors: Option<crate::monitors::ActiveMonitors>,
    pub monitor_cancel: Option<tokio_util::sync::CancellationToken>,
}

/// The session manager. One per app instance.
pub struct SessionManager {
    active: Mutex<Option<ActiveSession>>,
    data_dir: std::path::PathBuf,
    config: AppConfig,
}

impl SessionManager {
    pub fn new(config: AppConfig, data_dir: std::path::PathBuf) -> Self {
        Self {
            active: Mutex::new(None),
            data_dir,
            config,
        }
    }

    /// Join a session using an exam code.
    /// Calls POST /api/v1/sessions/join
    pub async fn join(
        &self,
        exam_code: String,
        student_id: String,
        consent_given: bool,
    ) -> AppResult<SessionInfo> {
        if !consent_given {
            return Err(AppError::Validation("Consent required".into()));
        }

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| AppError::Network(e.to_string()))?;

        let url = format!("{}/api/v1/sessions/join", self.config.server_base_url);
        let body = serde_json::json!({
            "exam_code": exam_code,
            "student_id": student_id,
        });

        let resp = client
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| AppError::Network(e.to_string()))?;

        let status = resp.status();
        if status == 404 {
            return Err(AppError::NotFound("Exam code not found".into()));
        }
        if status == 403 {
            return Err(AppError::Unauthorized);
        }
        if status == 410 {
            return Err(AppError::Server("SESSION_ENDED".into()));
        }
        if status == 409 {
            return Err(AppError::Server("ALREADY_JOINED".into()));
        }
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::Server(text));
        }

        let json: serde_json::Value = resp.json().await
            .map_err(|e| AppError::Network(e.to_string()))?;

        let session_id = json["session_id"].as_str().unwrap_or("").to_string();
        let token = json["token"].as_str().unwrap_or("").to_string();
        let exam_title = json["exam"]["title"].as_str().unwrap_or("").to_string();
        let exam_url = json["exam"]["url"].as_str().unwrap_or("").to_string();
        let student_name = json["student_name"].as_str().unwrap_or("").to_string();
        let starts_at_ms = json["exam"]["starts_at_ms"].as_u64().unwrap_or(0);
        let ends_at_ms = json["exam"]["ends_at_ms"].as_u64().unwrap_or(0);
        let server_time_ms = json["server_time_ms"].as_u64().unwrap_or(0);
        let heartbeat_interval_ms = json["heartbeat_interval_ms"].as_u64().unwrap_or(30_000);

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

        // Build WS URL from HTTP base URL
        let ws_url = self.config.server_base_url
            .replace("https://", "wss://")
            .replace("http://", "ws://")
            + "/ws";

        // Persist session to DB
        {
            let conn = db_conn.lock().await;
            session_repo::insert_session(&conn, &SessionRow {
                id: session_id.clone(),
                code: exam_code.clone(),
                token: token.clone(),
                server_base_url: self.config.server_base_url.clone(),
                ws_url: ws_url.clone(),
                chain_seed: session_id.clone(), // chain seed = session_id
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
        let pipeline = EventPipeline::start(
            session_id.clone(),
            session_id.clone(), // chain seed
            0,
            String::new(),
            Arc::new(move |event| {
                let mut conn = db_for_pipeline.blocking_lock();
                crate::store::outbox::insert_event_tx(&mut *conn, &event)
            }),
            Arc::new(|_summary| {}), // summary callback (wired to tauri emit in commands layer)
            notify_sync.clone(),
        );

        let sync = SyncService::new();

        let mut active = self.active.lock().await;
        *active = Some(ActiveSession {
            session_id,
            token,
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

    /// Start the exam session (transition Ready -> InProgress)
    pub async fn start(&self) -> AppResult<()> {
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
                .replace("http://", "ws://") + "/ws",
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

        tracing::info!(session_id = %sess.session_id, "Exam session started");
        Ok(())
    }

    /// Finish the exam session (transition InProgress -> Finishing)
    pub async fn finish(&self) -> AppResult<()> {
        let mut active = self.active.lock().await;
        let sess = active.as_mut().ok_or(AppError::InvalidState("No active session".into()))?;
        if !sess.state.can_transition_to(SessionState::Finishing) {
            return Err(AppError::InvalidState(
                format!("Cannot finish from state {:?}", sess.state)
            ));
        }
        sess.state = SessionState::Finishing;
        let now = crate::events::pipeline::now_ms() as i64;

        // Stop monitors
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
            serde_json::json!({ "reason": "student_finish" }),
            None,
        ));

        // Update DB
        {
            let conn = sess.db_conn.lock().await;
            conn.execute(
                "UPDATE session SET state = ?1, ended_at = ?2, finish_reason = ?3 WHERE id = ?4",
                rusqlite::params![
                    SessionState::Finishing.as_db_str(),
                    now,
                    "student_finish",
                    sess.session_id,
                ],
            )?;
        }

        tracing::info!(session_id = %sess.session_id, "Exam session finishing");
        Ok(())
    }

    /// Get current session state
    pub async fn get_state(&self) -> Option<SessionState> {
        let active = self.active.lock().await;
        active.as_ref().map(|s| s.state)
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
}
