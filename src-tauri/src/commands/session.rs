use tauri::{Emitter, Manager, State};

use crate::app_state::AppState;
use crate::error::ErrorResponse;
use crate::session::manager::SessionInfo;
use crate::session::preflight::PreflightReport;
use crate::store::session_repo::{RecoveryInfo, SessionSnapshot};

fn map_err(e: crate::error::AppError) -> String {
    serde_json::to_string(&ErrorResponse::from(&e)).unwrap_or_else(|_| e.to_string())
}

#[tauri::command]
pub async fn audio_status(state: State<'_, AppState>) -> Result<Option<crate::monitors::audio::AudioStatus>, String> {
    Ok(state.session_manager.audio_status().await)
}

/// Join an exam session using an exam code
#[tauri::command]
pub async fn session_join(
    state: State<'_, AppState>,
    app_handle: tauri::AppHandle,
    exam_code: String,
    student_name: String,
    student_id: String,
) -> Result<SessionInfo, String> {
    state
        .session_manager
        .join(exam_code, student_name, student_id, app_handle)
        .await
        .map_err(map_err)
}

/// Cancel the current session
#[tauri::command]
pub async fn session_cancel(state: State<'_, AppState>) -> Result<(), String> {
    state.session_manager.cancel().await.map_err(map_err)
}

/// Run preflight checks
#[tauri::command]
pub async fn preflight_run(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<PreflightReport, String> {
    state
        .session_manager
        .run_preflight(super::webcam::camera_access(&app, false), |_id, _ok, _msg| {})
        .await
        .map_err(map_err)
}

/// Start the exam (transition Ready -> InProgress) and open unified fullscreen exam window
pub async fn perform_start(app_handle: &tauri::AppHandle, session_id: &str, exam_url: Option<String>) -> Result<(), String> {
    let state = app_handle.state::<AppState>();
    let mut lockdown = state.lockdown_manager.lock().await;
    let access = super::webcam::camera_access(app_handle, false);
    let start = state.session_manager.start(session_id, exam_url, access, |exam_url, policy, events, webcam| {
        let handle = crate::webview::exam_window::create_exam_window(
            app_handle, exam_url, policy, state.dev_mode, events.clone(), webcam,
        )?;
        #[cfg(windows)]
        {
            let hwnd = handle.window.hwnd().map_err(|error| {
                crate::error::AppError::Internal(error.to_string())
            })?;
            Ok((hwnd.0 as isize, policy.clone(), events))
        }
        #[cfg(not(windows))]
        Ok(())
    }).await;
    let (window, deadline, cancelled) = match start {
        Ok(started) => started,
        Err(crate::error::AppError::Validation(message)) if message == "WEBCAM_CONSENT_REQUIRED" => {
            let _ = app_handle.emit_to("main", "webcam-access-revoked", ());
            return Err(message);
        }
        Err(crate::error::AppError::PreflightFailed(id, message)) => {
            let _ = app_handle.emit_to("main", "preflight-check-failed", serde_json::json!({"id": id, "message": message}));
            return Err(map_err(crate::error::AppError::PreflightFailed(id, message)));
        }
        Err(error) => {
            if state.session_manager.get_state().await != Some(crate::session::state::SessionState::InProgress) {
                crate::webview::exam_window::close_exam_windows(app_handle);
            }
            let _ = app_handle.emit("hud-notice", serde_json::json!({
                "level": "warning",
                "text": "Không thể mở cửa sổ thi. Ứng dụng sẽ thử lại.",
            }));
            return Err(map_err(error));
        }
    };
    #[cfg(windows)]
    lockdown.engage(window.0, &window.1, app_handle.clone(), window.2);

    if let Some(deadline) = deadline {
        let app = app_handle.clone();
        let id = session_id.to_owned();
        tauri::async_runtime::spawn(async move {
            tokio::select! {
                _ = cancelled.cancelled() => {}
                _ = tokio::time::sleep_until(deadline) => {
                    if let Err(error) = perform_finish_for(&app, "expired", Some(&id)).await {
                        tracing::warn!(%error, "Cannot finish expired exam");
                    }
                }
            }
        });
    }
    if let Some(main) = app_handle.get_webview_window("main") {
        let _ = main.eval("window.location.hash = '#/running'");
    }
    let _ = app_handle.emit("session-state", serde_json::json!({ "state": "IN_PROGRESS" }));
    Ok(())
}

/// Shared finish orchestration:
///   1. Disengage lockdown immediately (hook, foreground guard, TOPMOST)
///   2. Stop monitors, emit SESSION_ENDED, clear active session
///   3. Close exam window (+ child hud/exam webviews) & show main at #/summary immediately
///   4. Flush pipeline/outbox, POST /finish, mark FINISHED in DB, emit sync-status & session-state
pub async fn perform_finish(app_handle: &tauri::AppHandle, reason: &str) -> Result<(), String> {
    perform_finish_for(app_handle, reason, None).await
}

pub async fn perform_finish_for(
    app_handle: &tauri::AppHandle,
    reason: &str,
    session_id: Option<&str>,
) -> Result<(), String> {
    let state = app_handle.state::<AppState>();

    let pending_finish = {
        let mut lockdown = state.lockdown_manager.lock().await;
        if let Some(id) = session_id {
            if state.session_manager.state_for(id).await.is_none() {
                return Ok(());
            }
        }
        let pending = state.session_manager.begin_finish(reason).await.map_err(map_err)?;
        lockdown.disengage();
        pending
    };

    // 3. Close exam + HUD immediately and restore main window at #/summary
    tracing::info!("Step 3: Closing exam windows and showing main window...");
    crate::webview::exam_window::close_exam_windows(app_handle);
    if let Some(main) = app_handle.get_webview_window("main") {
        tracing::info!("Navigating main window to #/summary");
        let _ = main.eval(if reason == "blocked" {
            "window.location.hash = '#/summary?blocked=1'"
        } else {
            "window.location.hash = '#/summary'"
        });
        let _ = main.show();
        let _ = main.unminimize();
        let _ = main.set_focus();
        tracing::info!("Main window restored");
    } else {
        tracing::warn!("Main window not found");
    }
    let _ = app_handle.emit("session-state", serde_json::json!({ "state": "FINISHING" }));

    // 4. Flush outbox + POST /finish + mark FINISHED in SQLite (up to 15s)
    tracing::info!("Step 4: Completing finish (flushing outbox, calling POST /finish)...");
    state
        .session_manager
        .complete_finish(pending_finish, Some(app_handle))
        .await;

    tracing::info!("perform_finish completed successfully");
    Ok(())
}

/// Finish the exam — close exam/HUD windows, navigate main to /summary
#[tauri::command]
pub async fn session_finish(
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    tracing::info!("session_finish called");
    perform_finish(&app_handle, "student_finish").await
}

/// Get current session state
#[tauri::command]
pub async fn session_get_state(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let s = state.session_manager.get_state().await;
    Ok(s.map(|st| st.as_db_str().to_string()))
}

/// Get snapshot of the active session (for HUD / Summary hydration)
#[tauri::command]
pub async fn session_get_snapshot(
    state: State<'_, AppState>,
) -> Result<Option<SessionSnapshot>, String> {
    state.session_manager.get_snapshot().await.map_err(map_err)
}

/// Get recovery info (if a session was interrupted)
#[tauri::command]
pub async fn session_get_recovery(
    state: State<'_, AppState>,
) -> Result<Option<RecoveryInfo>, String> {
    state.session_manager.get_recovery().await.map_err(map_err)
}

/// Resume an interrupted session
#[tauri::command]
pub async fn session_resume(
    state: State<'_, AppState>,
    app_handle: tauri::AppHandle,
    session_id: String,
) -> Result<SessionInfo, String> {
    state.session_manager.resume(&session_id, app_handle).await.map_err(map_err)
}

/// Discard a recovery-candidate session
#[tauri::command]
pub async fn session_discard(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), String> {
    state.session_manager.discard_recovery(&session_id).await.map_err(map_err)
}

/// Emergency exit with code verification
#[tauri::command]
pub async fn emergency_exit(
    state: State<'_, AppState>,
    code: String,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    if state.dev_mode || state.session_manager.check_emergency_exit(&code).await {
        tracing::warn!("Emergency exit authorized");
        // Disengage lockdown & finish session cleanly with emergency_exit reason if active
        state.lockdown_manager.lock().await.disengage();
        if let Ok(pending) = state.session_manager.begin_finish("emergency_exit").await {
            crate::webview::exam_window::close_exam_windows(&app_handle);
            state
                .session_manager
                .complete_finish(pending, Some(&app_handle))
                .await;
        } else {
            crate::webview::exam_window::close_exam_windows(&app_handle);
        }
        app_handle.exit(0);
        return Ok(());
    }
    Err(map_err(crate::error::AppError::WrongCode))
}

/// Reload exam view (called from HUD)
#[tauri::command]
pub async fn session_reload_exam(app_handle: tauri::AppHandle) -> Result<(), String> {
    if let Some(webview) = app_handle.get_webview("exam") {
        let _ = webview.eval("location.reload()");
    } else if let Some(window) = app_handle.get_webview_window("exam") {
        let _ = window.eval("location.reload()");
    }
    Ok(())
}

/// Get current sync status
#[tauri::command]
pub async fn sync_get_status(
    state: State<'_, AppState>,
) -> Result<crate::sync::protocol::SyncStatus, String> {
    Ok(state.session_manager.get_sync_status().await)
}

/// Trigger sync retry immediately
#[tauri::command]
pub async fn sync_retry_now(
    state: State<'_, AppState>,
    app_handle: tauri::AppHandle,
    session_id: Option<String>,
) -> Result<(), String> {
    if let Some(id) = session_id {
        let status = state.session_manager.retry_finished(&id).await.map_err(map_err)?;
        let _ = app_handle.emit("sync-status", status);
    } else {
        state.session_manager.trigger_sync().await;
    }
    Ok(())
}

/// List recent events (Dev Mode only)
#[tauri::command]
pub async fn debug_list_events(
    state: State<'_, AppState>,
    limit: usize,
) -> Result<Vec<crate::events::model::EventSummary>, String> {
    if !state.dev_mode {
        return Ok(vec![]);
    }
    state.session_manager.list_recent_events(limit).await.map_err(map_err)
}

