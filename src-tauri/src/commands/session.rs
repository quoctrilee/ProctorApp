use tauri::State;

use crate::app_state::AppState;
use crate::error::ErrorResponse;
use crate::session::manager::SessionInfo;
use crate::session::preflight::PreflightReport;
use crate::store::session_repo::RecoveryInfo;

fn map_err(e: crate::error::AppError) -> String {
    serde_json::to_string(&ErrorResponse::from(&e)).unwrap_or_else(|_| e.to_string())
}

/// Join an exam session using an exam code
#[tauri::command]
pub async fn session_join(
    state: State<'_, AppState>,
    exam_code: String,
    student_id: String,
    consent_given: bool,
) -> Result<SessionInfo, String> {
    state
        .session_manager
        .join(exam_code, student_id, consent_given)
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

/// Start the exam (transition Ready -> InProgress)
#[tauri::command]
pub async fn session_start(state: State<'_, AppState>) -> Result<(), String> {
    state.session_manager.start().await.map_err(map_err)
}

/// Finish the exam
#[tauri::command]
pub async fn session_finish(state: State<'_, AppState>) -> Result<(), String> {
    state.session_manager.finish().await.map_err(map_err)
}

/// Get current session state
#[tauri::command]
pub async fn session_get_state(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let s = state.session_manager.get_state().await;
    Ok(s.map(|st| st.as_db_str().to_string()))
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
        app_handle.exit(0);
        return Ok(());
    }
    Err(map_err(crate::error::AppError::WrongCode))
}

/// Reload exam view (called from HUD)
#[tauri::command]
pub async fn session_reload_exam(app_handle: tauri::AppHandle) -> Result<(), String> {
    use tauri::Manager;
    if let Some(window) = app_handle.get_webview_window("exam") {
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
