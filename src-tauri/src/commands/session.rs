use tauri::{Emitter, Manager, State};

use crate::app_state::AppState;
use crate::error::ErrorResponse;
use crate::session::manager::SessionInfo;
use crate::session::preflight::PreflightReport;
use crate::store::session_repo::{RecoveryInfo, SessionSnapshot};

fn map_err(e: crate::error::AppError) -> String {
    serde_json::to_string(&ErrorResponse::from(&e)).unwrap_or_else(|_| e.to_string())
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
    tracing::info!(exam_code = %exam_code, student_id = %student_id, "session_join called");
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
pub async fn preflight_run(state: State<'_, AppState>) -> Result<PreflightReport, String> {
    let dev_mode = state.dev_mode;
    state
        .session_manager
        .run_preflight(dev_mode, |_id, _ok, _msg| {})
        .await
        .map_err(map_err)
}

/// Start the exam (transition Ready -> InProgress) and open unified fullscreen exam window
#[tauri::command]
pub async fn session_start(
    state: State<'_, AppState>,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    let exam_url = state.session_manager.start().await.map_err(map_err)?;

    let dev_mode = state.dev_mode;
    let policy = state.session_manager.get_policy().await;
    match crate::webview::exam_window::create_exam_window(&app_handle, &exam_url, &policy, dev_mode) {
        Ok(handle) => {
            // Convert HWND to Send-safe isize BEFORE any `.await` so the command future stays Send.
            #[cfg(target_os = "windows")]
            let hwnd_raw = handle.window.hwnd().ok().map(|h| h.0 as isize);
            drop(handle);

            #[cfg(target_os = "windows")]
            if let Some(raw) = hwnd_raw {
                let mut lockdown = state.lockdown_manager.lock().await;
                lockdown.engage(raw);
            }
            tracing::info!(url = %exam_url, "Unified exam window opened");
        }
        Err(e) => {
            tracing::error!("Failed to open exam window: {}", e);
            return Err(map_err(crate::error::AppError::Internal(format!(
                "Cannot open exam window: {}",
                e
            ))));
        }
    }
    Ok(())
}

/// Shared finish orchestration:
///   1. Disengage lockdown immediately (hook, foreground guard, TOPMOST)
///   2. Stop monitors, emit SESSION_ENDED, clear active session
///   3. Close exam window (+ child hud/exam webviews) & show main at #/summary immediately
///   4. Flush pipeline/outbox, POST /finish, mark FINISHED in DB, emit sync-status & session-state
pub async fn perform_finish(app_handle: &tauri::AppHandle, reason: &str) -> Result<(), String> {
    let state = app_handle.state::<AppState>();

    // 1. Disengage lockdown FIRST (spec §4: "Gỡ keyboard hook và kiosk trước tiên")
    {
        let mut lockdown = state.lockdown_manager.lock().await;
        lockdown.disengage();
    }

    // 2. Begin finish (stops monitors, records SESSION_ENDED, removes active session)
    let pending_finish = state
        .session_manager
        .begin_finish(reason)
        .await
        .map_err(map_err)?;

    // 3. Close exam + HUD immediately and restore main window at #/summary
    crate::webview::exam_window::close_exam_windows(app_handle);
    if let Some(main) = app_handle.get_webview_window("main") {
        let _ = main.eval("window.location.hash = '#/summary'");
        let _ = main.show();
        let _ = main.unminimize();
        let _ = main.set_focus();
    }
    let _ = app_handle.emit("session-state", serde_json::json!({ "state": "FINISHING" }));

    // 4. Flush outbox + POST /finish + mark FINISHED in SQLite (up to 15s)
    state
        .session_manager
        .complete_finish(pending_finish, Some(app_handle))
        .await;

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
pub async fn session_resume(state: State<'_, AppState>) -> Result<(), String> {
    state.session_manager.resume().await.map_err(map_err)
}

/// Discard a recovery-candidate session
#[tauri::command]
pub async fn session_discard(state: State<'_, AppState>) -> Result<(), String> {
    state.session_manager.discard_recovery().await.map_err(map_err)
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
pub async fn sync_retry_now(state: State<'_, AppState>) -> Result<(), String> {
    state.session_manager.trigger_sync().await;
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

