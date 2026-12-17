// Session lifecycle manager
// Coordinates: state machine, DB persistence, EventPipeline, SyncService

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::{Mutex, Notify};
use serde::{Deserialize, Serialize};
use tauri::Emitter;
use ts_rs::TS;

use crate::config::AppConfig;
use crate::monitors::webcam::Feed;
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

fn machine_id_for_room(code: &str, version: u64) -> AppResult<String> {
    use sha2::{Digest, Sha256};

    // Only the room-specific digest leaves the Windows client.
    #[cfg(windows)]
    if version == 2 {
        use winreg::{enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY}, RegKey};
        let guid: String = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(r"SOFTWARE\Microsoft\Cryptography", KEY_READ | KEY_WOW64_64KEY)
            .and_then(|key| key.get_value("MachineGuid"))
            .map_err(|_| AppError::Internal("Không thể đọc mã máy Windows".into()))?;
        let guid = uuid::Uuid::parse_str(guid.trim())
            .map_err(|_| AppError::Internal("Mã máy Windows không hợp lệ".into()))?;
        let room = code.trim().to_uppercase();
        return Ok(hex::encode(Sha256::digest(format!("ProctorApp:v2:{room}:{guid}"))));
    }

    // An interrupted exam created by the previous build still uses its original ID.
    let computer = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME"))
        .map_err(|_| AppError::Internal("Không xác định được tên máy".into()))?;
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "unknown-user".into());
    Ok(hex::encode(Sha256::digest(format!("{computer}:{user}"))))
}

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum WebcamConsent {
    Pending,
    Requesting(uuid::Uuid),
    Granted,
}

/// Active session context (held in memory while session is live)
#[allow(dead_code)]
struct ActiveSession {
    upload_evidence: bool,
    webcam_consent: WebcamConsent,
    webcam: Option<Arc<Feed>>,
    pub session_id: String,
    pub token: String,
    pub exam_url: String,
    pub policy: Policy,
    pub state: SessionState,
    pub pipeline: EventPipeline,
    warning_count: Arc<AtomicU64>,
    pub sync: SyncService,
    pub db_conn: Arc<Mutex<rusqlite::Connection>>,
    pub notify_sync: Arc<Notify>,
    pub monitors: Option<crate::monitors::ActiveMonitors>,
    pub monitor_cancel: Option<tokio_util::sync::CancellationToken>,
}

impl ActiveSession {
    /// Access can be revoked while waiting for the teacher. Only Consent may prompt.
    async fn verify_webcam_access(
        &mut self,
        check: impl std::future::Future<Output = AppResult<()>>,
    ) -> AppResult<()> {
        if !self.policy.webcam_enabled && !self.policy.enable_microphone {
            return Ok(());
        }
        if self.webcam_consent == WebcamConsent::Granted && (!self.policy.webcam_enabled || check.await.is_ok()) {
            return Ok(());
        }
        if self.state == SessionState::Ready {
            let conn = self.db_conn.lock().await;
            session_repo::update_session_state(&conn, &self.session_id, SessionState::Joined)?;
            self.state = SessionState::Joined;
        }
        self.webcam_consent = WebcamConsent::Pending;
        Err(AppError::Validation("WEBCAM_CONSENT_REQUIRED".into()))
    }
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

// The former bundled mock server used port 8787. Never send its credentials or
// outbox to the configured dashboard, whose database contains different sessions.
fn is_retired_mock_server(stored: &str, configured: &str) -> bool {
    fn is_mock(endpoint: &str) -> bool {
        matches!(endpoint.trim_end_matches('/'),
            "http://127.0.0.1:8787" | "http://localhost:8787" | "http://[::1]:8787")
    }

    is_mock(stored) && !is_mock(configured)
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
        self.join_internal(exam_code, student_name, student_id, app_handle, None).await
    }

    async fn join_internal(
        &self,
        exam_code: String,
        student_name: String,
        student_id: String,
        app_handle: tauri::AppHandle,
        recovery: Option<(&str, u64)>,
    ) -> AppResult<SessionInfo> {
        let mut active = self.active.lock().await;
        if active.is_some() {
            return Err(AppError::InvalidState("A session is already active".into()));
        }
        self.config.validate_server_url()?;
        let (recovery_id, version) = recovery.unzip();
        // Joining rotates the server token. Keep the old token valid for pending /finish retries.
        if self.find_recovery(Some(exam_code.trim().to_uppercase())).await?.is_some() {
            return Err(AppError::InvalidState(
                "Máy này đã kết thúc phiên trong phòng. Chọn “Xem phiên thi trước” để gửi lại dữ liệu.".into(),
            ));
        }
        let device_version = version.unwrap_or(2);
        let machine_id = machine_id_for_room(&exam_code, device_version)?;

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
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
                "dev_mode": AppConfig::is_dev_mode(),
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
        let chain_seed = json["chain_seed"].as_str()
            .unwrap_or("")
            .to_string();
        if uuid::Uuid::parse_str(&session_id).is_err() || token.is_empty() || chain_seed.is_empty() {
            return Err(AppError::Server("Invalid join response".into()));
        }

        if recovery_id.is_some_and(|id| id != session_id) {
            return Err(AppError::InvalidState("Máy chủ trả về một phiên khác".into()));
        }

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
            "device_version": device_version,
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

        // Persist session to DB
        let (initial_seq, initial_hash, initial_warnings) = {
            let mut conn = db_conn.lock().await;
            let tx = conn.transaction()?;
            let server_seq = json["last_seq"].as_u64().unwrap_or(0);
            let server_hash = json["last_hash"].as_str().unwrap_or(&chain_seed);
            let chain = if let Some(row) = session_repo::get_session_by_id(&tx, &session_id)? {
                let (seq, hash) = if row.last_seq > server_seq {
                    (row.last_seq, row.last_hash)
                } else {
                    (server_seq, server_hash.to_string())
                };
                tx.execute(
                    "UPDATE session SET token = ?1, policy_json = ?2, state = 'JOINED', last_seq = ?3, last_hash = ?4, finish_reason = NULL, ended_at = NULL, finish_synced = 0, exam_json = ?6, student_json = ?7, clock_offset_ms = ?8 WHERE id = ?5",
                    rusqlite::params![token, policy_json, seq, hash, session_id, exam_json, student_json, clock_offset_ms],
                )?;
                crate::store::outbox::mark_sent(&tx, &session_id, server_seq)?;
                (seq, hash)
            } else {
                session_repo::insert_session(&tx, &SessionRow {
                    id: session_id.clone(),
                    code: exam_code.clone(),
                    token: token.clone(),
                    server_base_url: self.config.server_base_url.clone(),
                    ws_url: String::new(),
                    chain_seed: chain_seed.clone(),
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
                    last_seq: server_seq,
                    last_hash: server_hash.to_string(),
                })?;
                (server_seq, server_hash.to_string())
            };
            let warnings = crate::store::outbox::initial_warning_count(
                &tx, &session_id, server_seq, &json["event_counts"],
            )?;
            tx.commit()?;
            (chain.0, chain.1, warnings)
        };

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
        let warning_count = Arc::new(AtomicU64::new(initial_warnings));
        let warnings = warning_count.clone();
        let event_session_id = session_id.clone();
        let on_summary_cb = Arc::new(move |summary: crate::events::model::EventSummary| {
            // Called once after a successful insert, never on sync retries.
            if summary.severity != crate::events::model::Severity::Info {
                warnings.fetch_add(1, Ordering::Relaxed);
            }
            tracing::debug!(
                seq = summary.seq,
                event_type = %summary.event_type,
                severity = ?summary.severity,
                ts = summary.ts,
                "Event recorded"
            );
            let _ = app_handle_for_summary.emit("event-recorded", serde_json::json!({
                "session_id": event_session_id,
                "warning_count": warnings.load(Ordering::Relaxed),
                "seq": summary.seq,
                "event_type": summary.event_type,
                "severity": format!("{:?}", summary.severity).to_lowercase(),
                "ts": summary.ts,
            }));
        });

        let pipeline = EventPipeline::start(
            session_id.clone(),
            chain_seed,
            initial_seq,
            initial_hash,
            Arc::new(move |event| {
                let mut conn = db_for_pipeline.blocking_lock();
                crate::store::outbox::insert_event_tx(&mut *conn, &event)
            }),
            on_summary_cb,
            notify_sync.clone(),
        );

        if recovery_id.is_some() {
            pipeline.send(crate::events::model::RawEvent::new(
                crate::events::catalog::SESSION_RESUMED,
                crate::events::model::EventSource::App,
                crate::events::model::Severity::Info,
                serde_json::json!({ "last_seq": initial_seq }),
                None,
            ));
        }
        let sync_client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(5))
            .build()?;
        let http = HttpFallback::new(sync_client, self.config.server_base_url.clone(), token.clone(), session_id.clone());
        let mut sync = SyncService::new();
        sync.start(http, session_id.clone(), db_conn.clone(), notify_sync.clone(), app_handle, heartbeat_interval_ms);
        *active = Some(ActiveSession {
            upload_evidence: json["upload_evidence"] == true,
            webcam_consent: WebcamConsent::Pending,
            webcam: None,
            session_id,
            token,
            exam_url: info.exam_url.clone(),
            policy,
            state: SessionState::Joined,
            pipeline,
            warning_count,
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
        if let Some(state) = self.get_state().await {
            if !state.can_transition_to(SessionState::Idle) {
                return Err(AppError::InvalidState(format!("Cannot cancel from state {state:?}")));
            }
            let pending = self.begin_finish("cancelled").await?;
            self.complete_finish(pending, None).await;
        }
        Ok(())
    }

    pub async fn state_for(&self, id: &str) -> Option<SessionState> {
        self.active.lock().await.as_ref()
            .filter(|session| session.session_id == id)
            .map(|session| session.state)
    }

    pub async fn audio_status(&self) -> Option<crate::monitors::audio::AudioStatus> {
        let active = self.active.lock().await;
        Some(active.as_ref()?.monitors.as_ref()?.audio.as_ref()?.status())
    }

    pub async fn webcam_feed(&self) -> Option<Arc<Feed>> {
        self.active.lock().await.as_ref()?.webcam.clone()
    }

    pub async fn accept_webcam_policy(
        &self,
        id: &str,
        enabled: bool,
        microphone: bool,
        permission: impl std::future::Future<Output = AppResult<()>>,
    ) -> AppResult<()> {
        let mut active = self.active.lock().await;
        let session = active.as_mut().filter(|s| s.session_id == id && s.state == SessionState::Joined)
            .ok_or_else(|| AppError::InvalidState("Phiên không còn ở phòng chờ".into()))?;
        if enabled != session.policy.webcam_enabled || microphone != session.policy.enable_microphone {
            return Err(AppError::Validation("Yêu cầu giám sát đã thay đổi. Vui lòng đọc lại thông báo.".into()));
        }
        if !enabled {
            session.webcam_consent = WebcamConsent::Granted;
            return Ok(());
        }
        // Keep heartbeat and cancellation responsive while Windows asks for access.
        let request = WebcamConsent::Requesting(uuid::Uuid::now_v7());
        session.webcam_consent = request;
        drop(active);
        let result = permission.await;
        let mut active = self.active.lock().await;
        let session = active.as_mut().filter(|s| {
            s.session_id == id && s.state == SessionState::Joined
                && s.policy.webcam_enabled && s.webcam_consent == request
        }).ok_or_else(|| AppError::InvalidState("Yêu cầu webcam đã hết hiệu lực".into()))?;
        session.webcam_consent = if result.is_ok() {
            WebcamConsent::Granted
        } else {
            WebcamConsent::Pending
        };
        result
    }

    /// A changed room policy invalidates the previous disclosure and preflight.
    pub async fn update_waiting_policy(&self, id: &str, policy: &serde_json::Value) -> AppResult<Option<bool>> {
        let mut active = self.active.lock().await;
        if let Some(session) = active.as_mut().filter(|session| session.session_id == id &&
            matches!(session.state, SessionState::Joined | SessionState::Ready)) {
            let parsed = Policy::from_json(policy);
            if session.policy == parsed {
                return Ok(None);
            }
            let conn = session.db_conn.lock().await;
            conn.execute("UPDATE session SET policy_json = ?1, state = ?2 WHERE id = ?3",
                rusqlite::params![policy.to_string(), SessionState::Joined.as_db_str(), id])?;
            session.state = SessionState::Joined;
            session.webcam_consent = WebcamConsent::Pending;
            session.policy = parsed;
            return Ok(Some(session.policy.webcam_enabled));
        }
        Ok(None)
    }

    /// Run checks for the current session and persist the result of each recheck.
    pub async fn run_preflight(
        &self,
        camera_access: impl std::future::Future<Output = AppResult<()>>,
        on_progress: impl Fn(&str, bool, Option<&str>) + Send + 'static,
    ) -> AppResult<PreflightReport> {
        let mut active = self.active.lock().await;
        let sess = active.as_mut().ok_or(AppError::InvalidState("No active session".into()))?;
        if !matches!(sess.state, SessionState::Joined | SessionState::Ready) {
            return Err(AppError::InvalidState("Phiên đã rời phòng chờ".into()));
        }
        sess.verify_webcam_access(camera_access).await?;
        {
            let conn = sess.db_conn.lock().await;
            session_repo::update_session_state(&conn, &sess.session_id, SessionState::Joined)?;
        }
        sess.state = SessionState::Joined;

        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(5))
            .build()?;
        let before = now_ms();
        let server_time = async {
            let response = client.get(format!("{}/api/v1/health", self.config.server_base_url))
                .send().await.ok()?.error_for_status().ok()?;
            let body: serde_json::Value = response.json().await.ok()?;
            let after = now_ms();
            Some((body["server_time_ms"].as_u64()?, before + after.saturating_sub(before) / 2))
        }.await;
        let policy = sess.policy.clone();
        let mut report = tokio::task::spawn_blocking(move || {
            super::preflight::run_preflight(&policy, server_time, on_progress)
        }).await.map_err(|error| AppError::Internal(error.to_string()))?;

        if sess.policy.webcam_enabled {
            // The non-interactive permission check passed. No device is opened here.
            report.checks.push(super::preflight::CheckResult {
                id: "webcam_permission".into(),
                passed: true,
                message: Some("Webcam sẽ mở khi bắt đầu thi.".into()),
            });
        }
        if report.all_passed {
            let conn = sess.db_conn.lock().await;
            session_repo::update_session_state(&conn, &sess.session_id, SessionState::Ready)?;
            if let Some((server, local)) = server_time {
                if sess.policy.integrity_check && server.abs_diff(local) >= 60_000 {
                    sess.pipeline.send(crate::events::model::RawEvent::new(
                        "PREFLIGHT_RESULT", crate::events::model::EventSource::App,
                        crate::events::model::Severity::Info,
                        serde_json::json!({"clock_skew_ms": server.abs_diff(local)}), None,
                    ));
                }
                session_repo::update_clock_offset(&conn, &sess.session_id, server as i64 - local as i64)?;
            }
            sess.state = SessionState::Ready;
        }
        Ok(report)
    }

    /// Commit the start only once the exam window has been created.
    pub async fn start<T>(
        &self,
        session_id: &str,
        exam_url: Option<String>,
        camera_access: impl std::future::Future<Output = AppResult<()>>,
        open_window: impl FnOnce(&str, &Policy, crate::monitors::EventSender, Option<Arc<Feed>>) -> AppResult<T> + Send,
    ) -> AppResult<(T, Option<tokio::time::Instant>, tokio_util::sync::CancellationToken)> {
        let mut active = self.active.lock().await;
        let sess = active.as_mut().ok_or(AppError::InvalidState("No active session".into()))?;
        if sess.session_id != session_id || sess.state != SessionState::Ready {
            return Err(AppError::InvalidState("Phiên chưa sẵn sàng".into()));
        }
        sess.verify_webcam_access(camera_access).await?;
        let deadline = {
            let conn = sess.db_conn.lock().await;
            let row = session_repo::get_session_by_id(&conn, &sess.session_id)?
                .ok_or_else(|| AppError::NotFound("Không tìm thấy phiên".into()))?;
            let snapshot = row.to_snapshot();
            snapshot.exam["ends_at"].as_u64().filter(|end| *end > 0).and_then(|end| {
                let remaining = end.saturating_sub(now_ms().saturating_add_signed(row.clock_offset_ms));
                tokio::time::Instant::now().checked_add(std::time::Duration::from_millis(remaining))
            })
        };
        let policy = sess.policy.clone();
        let start_check = tokio::task::spawn_blocking(move || {
            if policy.enable_microphone {
                crate::monitors::audio::check_microphone().map_err(|msg| ("microphone_present", msg))?;
            }
            super::preflight::check_blocked_processes(&policy).map_err(|msg| ("blocked_processes", msg))
        }).await.map_err(|error| AppError::Internal(error.to_string()))?;
        if let Err((id, message)) = start_check {
            let conn = sess.db_conn.lock().await;
            session_repo::update_session_state(&conn, &sess.session_id, SessionState::Joined)?;
            sess.state = SessionState::Joined;
            return Err(AppError::PreflightFailed(id, message));
        }
        let webcam = sess.policy.webcam_enabled.then(|| Arc::new(Feed::new()));
        // Older servers supplied the URL at join. New ones release it with the start command.
        if let Some(url) = exam_url {
            sess.exam_url = url;
        }
        let window = open_window(&sess.exam_url, &sess.policy, sess.pipeline.raw_sender(), webcam.clone())?;
        {
            let conn = sess.db_conn.lock().await;
            session_repo::update_session_started(&conn, &sess.session_id, now_ms() as i64)?;
        }
        sess.state = SessionState::InProgress;

        // 3. Start OS Monitors
        let cancel = tokio_util::sync::CancellationToken::new();
        let mut monitor_ctx = crate::monitors::MonitorCtx::new(
            sess.pipeline.raw_sender(),
            cancel.clone(),
            AppConfig::is_dev_mode(),
            Arc::new(sess.policy.clone()),
        );
        monitor_ctx.evidence_stop = sess.sync.evidence_stop.clone();
        monitor_ctx.upload_evidence = sess.upload_evidence;
        monitor_ctx.webcam = webcam.clone();
        sess.webcam = webcam;
        let monitors = crate::monitors::start_all_monitors(monitor_ctx);
        sess.monitors = Some(monitors);
        sess.monitor_cancel = Some(cancel.clone());

        // 4. Emit EXAM_STARTED event
        let exam_url = sess.exam_url.clone();
        sess.pipeline.send(crate::events::model::RawEvent::new(
            crate::events::catalog::EXAM_STARTED,
            crate::events::model::EventSource::App,
            crate::events::model::Severity::Info,
            serde_json::json!({
                "trigger": "teacher",
                "url": exam_url.clone(),
            }),
            None,
        ));

        tracing::info!(session_id = %sess.session_id, url = %exam_url, "Exam session started");
        Ok((window, deadline, cancel))
    }

    /// Phase A of finishing a session: stops monitors, records `SESSION_ENDED`,
    /// updates SQLite to `FINISHING`, and removes the session from `self.active`
    /// so UI windows can close immediately without waiting on network I/O.
    pub async fn begin_finish(&self, reason: &str) -> AppResult<PendingFinish> {
        let mut active = self.active.lock().await;
        let sess = active.as_mut()
            .ok_or_else(|| AppError::InvalidState("No active session".into()))?;
        if reason == "cancelled" && !sess.state.can_transition_to(SessionState::Idle) {
            return Err(AppError::InvalidState(format!("Cannot cancel from state {:?}", sess.state)));
        }

        if !sess.state.can_transition_to(SessionState::Finishing)
            && !matches!(sess.state, SessionState::Joined | SessionState::Ready)
        {
            return Err(AppError::InvalidState(format!("Cannot finish from state {:?}", sess.state)));
        }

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

        let mut sess = active.take()
            .ok_or_else(|| AppError::InvalidState("No active session".into()))?;
        // Stop monitors immediately
        if let Some(cancel) = sess.monitor_cancel.take() {
            cancel.cancel();
        }
        if let Some(mut monitors) = sess.monitors.take() {
            monitors.stop_all();
        }
        // Webcam results stay in the current exam's memory only.
        sess.webcam = None;

        // Emit SESSION_ENDED event
        sess.pipeline.send(crate::events::model::RawEvent::new(
            crate::events::catalog::SESSION_ENDED,
            crate::events::model::EventSource::App,
            crate::events::model::Severity::Info,
            serde_json::json!({ "reason": reason }),
            None,
        ));

        tracing::info!(session_id = %sess.session_id, reason = reason, "Exam session finishing");
        if let Ok(mut status) = self.last_sync_status.lock() {
            *status = SyncStatus {
                connection: SyncConnection::Connecting,
                pending: 0,
                last_ack_at: None,
                last_error: None,
            };
        }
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
        mut pending: PendingFinish,
        app_handle: Option<&tauri::AppHandle>,
    ) {
        let _guard = self.finish_lock.lock().await;
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(15),
            self.flush_and_finish_inner(&mut pending),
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

    async fn flush_and_finish_inner(&self, pending: &mut PendingFinish) -> AppResult<()> {
        pending.pipeline.stop_and_wait().await?;
        pending.sync.stop_and_wait().await?;
        let http = self.finish_transport(&self.config.server_base_url, &pending.token, &pending.session_id)?;
        Self::send_finish(&http, &pending.db_conn, &pending.session_id, &pending.reason, pending.ended_at_ms).await
    }

    fn finish_transport(&self, base: &str, token: &str, id: &str) -> AppResult<HttpFallback> {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(5))
            .build()?;
        Ok(HttpFallback::new(client, base.to_string(), token.to_string(), id.to_string()))
    }

    async fn send_finish(
        http: &HttpFallback,
        db: &Mutex<rusqlite::Connection>,
        id: &str,
        reason: &str,
        ended_at_ms: u64,
    ) -> AppResult<()> {
        let (last_seq, mut pending_events) = {
            let conn = db.lock().await;
            let last_seq = conn.query_row(
                "SELECT last_seq FROM session WHERE id = ?1",
                [id],
                |row| row.get::<_, i64>(0),
            )? as u64;
            let events = crate::store::outbox::fetch_pending(&conn, id, 25)?;
            (last_seq, events)
        };

        while !pending_events.is_empty() {
            let up_to_seq = http.send_events(&pending_events).await?;
            let marked = {
                let conn = db.lock().await;
                let marked = crate::store::outbox::mark_sent(&conn, id, up_to_seq)?;
                pending_events = crate::store::outbox::fetch_pending(&conn, id, 25)?;
                marked
            };
            if marked == 0 && !pending_events.is_empty() {
                return Err(AppError::Server("Session sync made no progress".into()));
            }
        }

        http.finish(reason, last_seq, ended_at_ms).await?;
        Ok(())
    }

    pub async fn retry_finished(&self, id: &str) -> AppResult<SyncStatus> {
        if uuid::Uuid::parse_str(id).is_err() {
            return Err(AppError::Validation("Invalid session ID".into()));
        }
        let _guard = self.finish_lock.lock().await;
        let path = self.data_dir.join(format!("{id}.db"));
        if !path.is_file() {
            return Err(AppError::NotFound("Session database not found".into()));
        }
        let conn = db::open_db(&path)?;
        let row = session_repo::get_session_by_id(&conn, id)?
            .ok_or_else(|| AppError::NotFound("Session not found".into()))?;
        if is_retired_mock_server(&row.server_base_url, &self.config.server_base_url) {
            return Err(AppError::Validation("Phiên cũ thuộc máy chủ thử nghiệm đã ngừng sử dụng.".into()));
        }
        let (Some(reason), Some(ended_at)) = (&row.finish_reason, row.ended_at) else {
            return Err(AppError::InvalidState("Session has not ended".into()));
        };
        let db = Mutex::new(conn);
        if !row.finish_synced {
            let http = self.finish_transport(&row.server_base_url, &row.token, id)?;
            tokio::time::timeout(
                std::time::Duration::from_secs(15),
                Self::send_finish(&http, &db, id, reason, ended_at as u64),
            ).await.map_err(|_| AppError::Network("Sync timeout".into()))??;
            session_repo::update_session_finished(&*db.lock().await, id, true)?;
        }
        let status = SyncStatus {
            connection: SyncConnection::Online, pending: 0, last_ack_at: Some(now_ms()), last_error: None,
        };
        if let Ok(mut current) = self.last_sync_status.lock() {
            *current = status.clone();
        }
        Ok(status)
    }

    /// Finish the exam session end-to-end (convenience wrapper).
    pub async fn finish(&self) -> AppResult<()> {
        let pending = self.begin_finish("student_finish").await?;
        self.complete_finish(pending, None).await;
        Ok(())
    }

    /// Finish any active server session before the application exits.
    pub async fn shutdown(&self) -> AppResult<()> {
        if self.get_state().await.is_some() {
            let pending = self.begin_finish("app_closed").await?;
            self.complete_finish(pending, None).await;
        } else {
            // Let an in-flight finish complete before exiting.
            let _finish = self.finish_lock.lock().await;
        }
        Ok(())
    }

    /// Get current session state
    pub async fn get_state(&self) -> Option<SessionState> {
        let active = self.active.lock().await;
        active.as_ref().map(|s| s.state)
    }

    /// Get snapshot of the currently active session (used by HUD & Summary)
    pub async fn get_snapshot(&self) -> AppResult<Option<SessionSnapshot>> {
        let (db_conn, session_id, warnings) = {
            let active = self.active.lock().await;
            match active.as_ref() {
                Some(s) => (s.db_conn.clone(), s.session_id.clone(), s.warning_count.clone()),
                None => return Ok(None),
            }
        };
        let conn = db_conn.lock().await;
        Ok(session_repo::get_session_by_id(&conn, &session_id)?.map(|r| {
            let mut snapshot = r.to_snapshot();
            snapshot.warning_count = warnings.load(Ordering::Relaxed);
            snapshot
        }))
    }

    /// Get recovery info if a session was interrupted (looks at all DB files in data_dir)
    pub async fn get_recovery(&self) -> AppResult<Option<RecoveryInfo>> {
        self.find_recovery(None).await
    }

    async fn find_recovery(&self, pending_finish_room: Option<String>) -> AppResult<Option<RecoveryInfo>> {
        let data_dir = self.data_dir.clone();
        let configured_server = self.config.server_base_url.clone();
        tokio::task::spawn_blocking(move || -> AppResult<Option<RecoveryInfo>> {
            let entries = std::fs::read_dir(&data_dir)
                .map_err(|e| AppError::Internal(e.to_string()))?;
            let mut recovery: Option<RecoveryInfo> = None;
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("db") {
                    continue;
                }
                let Some(id) = path.file_stem().and_then(|id| id.to_str()) else { continue };
                if uuid::Uuid::parse_str(id).is_err() {
                    continue;
                }
                let conn = match db::open_db(&path) {
                    Ok(conn) => conn,
                    Err(error) => {
                        tracing::warn!(%id, %error, "Cannot open a recovery database");
                        continue;
                    }
                };
                let Some(row) = session_repo::get_session_by_id(&conn, id)? else { continue };
                if is_retired_mock_server(&row.server_base_url, &configured_server) {
                    continue;
                }
                if let Some(room) = &pending_finish_room {
                    if row.server_base_url != configured_server || row.code.trim().to_uppercase() != *room
                        || row.finish_reason.is_none() || row.started_at.is_none()
                    {
                        continue;
                    }
                }
                if (row.started_at.is_none() && !matches!(row.state.as_str(), "IN_PROGRESS" | "FINISHING" | "FINISHED"))
                    || row.finish_synced
                {
                    continue;
                }
                if recovery.as_ref().is_some_and(|candidate| candidate.joined_at >= row.joined_at) {
                    continue;
                }
                let snapshot = row.to_snapshot();
                recovery = Some(RecoveryInfo {
                    unsynced_events: crate::store::outbox::count_pending(&conn, &row.id)?,
                    exam_title: snapshot.exam["title"].as_str().unwrap_or_default().to_owned(),
                    joined_at: row.joined_at,
                    session_id: row.id,
                    state: if row.finish_reason.is_none() { "IN_PROGRESS".into() } else { row.state },
                });
            }
            Ok(recovery)
        })
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    }

    async fn open_recovery(&self, id: &str) -> AppResult<(rusqlite::Connection, SessionRow)> {
        if self.active.lock().await.is_some() || uuid::Uuid::parse_str(id).is_err() {
            return Err(AppError::InvalidState("Không thể khôi phục phiên này".into()));
        }
        let path = self.data_dir.join(format!("{id}.db"));
        if !path.is_file() {
            return Err(AppError::NotFound("Không tìm thấy dữ liệu phiên".into()));
        }
        let conn = db::open_db(&path)?;
        let row = session_repo::get_session_by_id(&conn, id)?
            .ok_or_else(|| AppError::NotFound("Không tìm thấy phiên".into()))?;
        Ok((conn, row))
    }

    pub async fn resume(&self, id: &str, app: tauri::AppHandle) -> AppResult<SessionInfo> {
        let (_, row) = self.open_recovery(id).await?;
        if row.state != "IN_PROGRESS" && (row.started_at.is_none() || row.finish_reason.is_some()) {
            return Err(AppError::InvalidState("Phiên đã kết thúc".into()));
        }
        if row.server_base_url != self.config.server_base_url {
            return Err(AppError::Validation("Hãy cấu hình lại địa chỉ máy chủ của phiên này".into()));
        }
        let student = row.to_snapshot().student;
        let name = student["name"].as_str().unwrap_or_default().to_owned();
        let student_id = student["id"].as_str().unwrap_or_default().to_owned();
        let version = student["device_version"].as_u64().unwrap_or(1);
        self.join_internal(row.code, name, student_id, app, Some((id, version))).await
    }

    pub async fn discard_recovery(&self, id: &str) -> AppResult<()> {
        {
            let _guard = self.finish_lock.lock().await;
            let (mut conn, row) = self.open_recovery(id).await?;
            if row.state == "IN_PROGRESS" || (row.started_at.is_some() && row.finish_reason.is_none()) {
                use crate::events::{catalog::SESSION_ENDED, hash::compute_hash, model::{Event, EventSource, Severity}};
                let ended_at = now_ms();
                let event_id = uuid::Uuid::now_v7().to_string();
                let seq = row.last_seq + 1;
                let payload = serde_json::json!({ "reason": "fatal_error" });
                let hash = compute_hash(&row.last_hash, &event_id, id, seq, SESSION_ENDED, ended_at, &payload);
                let tx = conn.transaction()?;
                crate::store::outbox::insert_event(&tx, &Event {
                    id: event_id, session_id: id.into(), seq, event_type: SESSION_ENDED.into(),
                    source: EventSource::App, severity: Severity::Info, ts: ended_at, mono_ms: 0,
                    payload, prev_hash: row.last_hash, hash,
                })?;
                session_repo::update_session_ended(&tx, id, ended_at as i64, "fatal_error")?;
                tx.commit()?;
            } else if !matches!(row.state.as_str(), "FINISHING" | "FINISHED") {
                return Err(AppError::InvalidState("Phiên này không cần khôi phục".into()));
            }
        }
        self.retry_finished(id).await?;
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

    #[cfg(windows)]
    #[test]
    fn machine_id_is_stable_within_one_room() {
        let first = machine_id_for_room("test-A", 2).unwrap();
        assert_eq!(first.len(), 64);
        assert_eq!(first, machine_id_for_room(" TEST-a ", 2).unwrap());
        assert_ne!(first, machine_id_for_room("TEST-B", 2).unwrap());
    }

    async fn waiting_session() -> SessionManager {
        let mgr = SessionManager::new(AppConfig::default(), std::path::PathBuf::new());
        let db = db::open_db(std::path::Path::new(":memory:")).unwrap();
        let notify_sync = Arc::new(Notify::new());
        let pipeline = EventPipeline::start(
            "waiting".into(), "seed".into(), 0, String::new(),
            Arc::new(|_| Ok(())), Arc::new(|_| {}), notify_sync.clone(),
        );
        *mgr.active.lock().await = Some(ActiveSession {
            upload_evidence: false,
            session_id: "waiting".into(), token: String::new(), exam_url: String::new(),
            policy: Policy::default(), state: SessionState::Joined,
            webcam_consent: WebcamConsent::Pending, webcam: None, monitors: None, monitor_cancel: None,
            pipeline, sync: SyncService::new(), db_conn: Arc::new(Mutex::new(db)), notify_sync,
            warning_count: Arc::default(),
        });
        mgr
    }

    #[tokio::test]
    async fn system_policy_changes_invalidate_ready_but_never_change_a_running_exam() {
        let mgr = waiting_session().await;
        mgr.active.lock().await.as_mut().unwrap().state = SessionState::Ready;
        let policy = serde_json::json!({"monitor_guard":false, "integrity_check":false});
        assert!(mgr.update_waiting_policy("waiting", &policy).await.unwrap().is_some());
        assert_eq!(mgr.get_state().await, Some(SessionState::Joined));
        assert!(!mgr.get_policy().await.integrity_check);
        mgr.active.lock().await.as_mut().unwrap().state = SessionState::Ready;
        assert_eq!(mgr.update_waiting_policy("waiting", &policy).await.unwrap(), None);
        assert_eq!(mgr.get_state().await, Some(SessionState::Ready));
        mgr.active.lock().await.as_mut().unwrap().state = SessionState::InProgress;
        let changed = serde_json::json!({"monitor_guard":true, "integrity_check":true});
        assert_eq!(mgr.update_waiting_policy("waiting", &changed).await.unwrap(), None);
        assert!(!mgr.get_policy().await.monitor_guard);
    }

    #[tokio::test]
    async fn audio_only_requires_consent_and_invalidates_ready() {
        let mgr = waiting_session().await;
        let policy = serde_json::json!({"webcam_enabled":false,"monitoring":{"audio":{"enabled":true}}});
        mgr.update_waiting_policy("waiting", &policy).await.unwrap();
        assert!(mgr.get_policy().await.enable_microphone);
        assert!(mgr.accept_webcam_policy("waiting", false, false, async { panic!() }).await.is_err());
        assert!(mgr.run_preflight(async { panic!() }, |_,_,_| {}).await.is_err());
        mgr.accept_webcam_policy("waiting", false, true, async { panic!() }).await.unwrap();
        mgr.active.lock().await.as_mut().unwrap().state = SessionState::Ready;
        mgr.update_waiting_policy("waiting", &serde_json::json!({"webcam_enabled":false,"enable_microphone":false})).await.unwrap();
        assert_eq!(mgr.get_state().await, Some(SessionState::Joined));
    }

    #[tokio::test]
    async fn webcam_policy_change_invalidates_ready_and_requires_fresh_consent() {
        let mgr = waiting_session().await;
        let on = serde_json::json!({"webcam": {"enabled": true}});
        let off = serde_json::json!({"webcam": {"enabled": false}});
        assert_eq!(mgr.update_waiting_policy("waiting", &off).await.unwrap(), Some(false));
        mgr.accept_webcam_policy("waiting", false, false, async { panic!("No camera permission for a disabled session") }).await.unwrap();
        mgr.active.lock().await.as_mut().unwrap().state = SessionState::Ready;
        assert_eq!(mgr.update_waiting_policy("waiting", &on).await.unwrap(), Some(true));
        assert_eq!(mgr.get_state().await, Some(SessionState::Joined));
        assert!(mgr.accept_webcam_policy("waiting", false, false, async { panic!() }).await.is_err());
        assert!(mgr.accept_webcam_policy("wrong-session", true, false, async { panic!() }).await.is_err());
        assert!(matches!(mgr.run_preflight(async { panic!() }, |_,_,_| {}).await, Err(AppError::Validation(_))));
        mgr.accept_webcam_policy("waiting", true, false, async { Ok(()) }).await.unwrap();
        assert_eq!(mgr.update_waiting_policy("waiting", &on).await.unwrap(), None);
        assert!(mgr.active.lock().await.as_ref().unwrap().webcam_consent == WebcamConsent::Granted);
        assert_eq!(mgr.update_waiting_policy("waiting", &off).await.unwrap(), Some(false));
        assert!(mgr.active.lock().await.as_ref().unwrap().webcam_consent == WebcamConsent::Pending);
        assert!(mgr.webcam_feed().await.is_none());
    }

    #[tokio::test]
    async fn webcam_denial_blocks_preflight_then_retry_grants_only_consent() {
        let mgr = waiting_session().await;
        let denied = async { Err(AppError::Validation("WEBCAM_ACCESS_REQUIRED".into())) };
        assert!(mgr.accept_webcam_policy("waiting", true, false, denied).await.is_err());
        assert!(matches!(mgr.run_preflight(async { panic!() }, |_,_,_| {}).await, Err(AppError::Validation(_))));
        mgr.accept_webcam_policy("waiting", true, false, async { Ok(()) }).await.unwrap();
        assert!(mgr.active.lock().await.as_ref().unwrap().webcam_consent == WebcamConsent::Granted);
        assert_eq!(mgr.get_state().await, Some(SessionState::Joined));
        assert!(mgr.webcam_feed().await.is_none());
    }

    #[tokio::test]
    async fn webcam_discards_permission_if_policy_changed_during_prompt() {
        let mgr = waiting_session().await;
        let result = mgr.accept_webcam_policy("waiting", true, false, async {
            assert!(mgr.webcam_feed().await.is_none());
            mgr.update_waiting_policy("waiting", &serde_json::json!({"webcam_enabled":false})).await?;
            mgr.update_waiting_policy("waiting", &serde_json::json!({})).await?;
            Ok(())
        }).await;
        assert!(result.is_err());
        assert!(matches!(mgr.run_preflight(async { panic!() }, |_,_,_| {}).await, Err(AppError::Validation(_))));
    }

    #[tokio::test]
    async fn webcam_permission_revoked_while_ready_returns_to_consent_before_opening_exam() {
        let mgr = waiting_session().await;
        mgr.accept_webcam_policy("waiting", true, false, async { Ok(()) }).await.unwrap();
        mgr.active.lock().await.as_mut().unwrap().state = SessionState::Ready;
        let revoked = async { Err(AppError::Validation("WEBCAM_ACCESS_REQUIRED".into())) };
        let result = mgr.start::<()>("waiting", None, revoked, |_, _, _, _| panic!("exam opened")).await;
        assert!(matches!(result, Err(AppError::Validation(_))));
        assert_eq!(mgr.get_state().await, Some(SessionState::Joined));
        assert!(mgr.webcam_feed().await.is_none());
        assert!(mgr.active.lock().await.as_ref().unwrap().webcam_consent == WebcamConsent::Pending);
    }

    #[tokio::test]
    async fn test_begin_finish_clears_active_session_and_marks_db() {
        let tmp_dir = std::env::temp_dir().join(format!("proctor_mgr_test_{}", uuid::Uuid::now_v7()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let id = uuid::Uuid::now_v7().to_string();
        let db_path = tmp_dir.join(format!("{id}.db"));
        let config = AppConfig::default();
        let conn = db::open_db(&db_path).unwrap();
        session_repo::insert_session(
            &conn,
            &SessionRow {
                id: id.clone(),
                code: "DEMO-1234".into(),
                token: "tok".into(),
                server_base_url: config.server_base_url.clone(),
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

        session_repo::update_session_started(&conn, &id, 2000).unwrap();
        let db_conn = Arc::new(Mutex::new(conn));
        let notify_sync = Arc::new(Notify::new());
        let db_for_pipe = db_conn.clone();
        let pipeline = EventPipeline::start(
            id.clone(),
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

        let mgr = SessionManager::new(config, tmp_dir.clone());
        {
            let mut active = mgr.active.lock().await;
            *active = Some(ActiveSession {
                upload_evidence: false,
                webcam_consent: WebcamConsent::Granted,
                webcam: Some(Arc::new(Feed::new())),
                session_id: id.clone(),
                token: "tok".into(),
                exam_url: "http://127.0.0.1:8787/demo-exam".into(),
                policy: Policy::default(),
                state: SessionState::InProgress,
                pipeline,
                warning_count: Arc::default(),
                sync: SyncService::new(),
                db_conn: db_conn.clone(),
                notify_sync,
                monitors: None,
                monitor_cancel: None,
            });
        }

        assert_eq!(mgr.get_state().await, Some(SessionState::InProgress));
        assert!(mgr.get_snapshot().await.unwrap().is_some());
        assert!(mgr.find_recovery(Some("DEMO-1234".into())).await.unwrap().is_none());

        let mut pending = mgr.begin_finish("student_finish").await.unwrap();
        assert_eq!(mgr.get_state().await, None);
        assert!(mgr.get_snapshot().await.unwrap().is_none());

        pending.pipeline.stop_and_wait().await.unwrap();
        pending.sync.stop_and_wait().await.unwrap();

        assert!(mgr.find_recovery(Some("DEMO-1234".into())).await.unwrap().is_some());
        assert!(mgr.find_recovery(Some("OTHER".into())).await.unwrap().is_none());
        let conn_guard = db_conn.lock().await;
        let row = session_repo::get_session_by_id(&conn_guard, &id).unwrap().unwrap();
        assert_eq!(row.state, "FINISHING");
        assert_eq!(row.finish_reason.as_deref(), Some("student_finish"));
        let events = crate::store::outbox::fetch_pending(&conn_guard, &id, 10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_type, crate::events::catalog::SESSION_ENDED);
        assert_eq!(crate::store::outbox::initial_warning_count(
            &conn_guard, &id, 0, &serde_json::Value::Null,
        ).unwrap(), 0);
        session_repo::update_session_finished(&conn_guard, &id, true).unwrap();
        drop(conn_guard);
        assert!(mgr.find_recovery(Some("DEMO-1234".into())).await.unwrap().is_none());
        drop(pending);
        drop(db_conn);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
