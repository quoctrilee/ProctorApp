use crate::{
    app_state::AppState,
    error::{AppError, AppResult},
    monitors::webcam::{Packet, ViewStatus},
    session::state::SessionState,
    webview::exam_window,
};
use tauri::{AppHandle, State};
use windows::{
    core::{w, HSTRING},
    Devices::Enumeration::{DeviceAccessInformation, DeviceAccessStatus, DeviceClass},
    Foundation::IAsyncOperation,
    Security::Authorization::AppCapabilityAccess::{
        AppCapability, AppCapabilityAccessStatus as Access,
    },
    Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

fn access_error() -> AppError {
    AppError::Validation("WEBCAM_ACCESS_REQUIRED".into())
}

// This runs on the launcher UI thread. Neither check starts a video stream.
fn check_or_request_access(allow_prompt: bool) -> AppResult<Option<IAsyncOperation<Access>>> {
    let capability = AppCapability::Create(&HSTRING::from("webcam"));
    match capability
        .as_ref()
        .ok()
        .and_then(|cap| cap.CheckAccess().ok())
    {
        Some(Access::Allowed) => Ok(None),
        Some(Access::UserPromptRequired) if allow_prompt => capability
            .and_then(|cap| cap.RequestAccessAsync())
            .map(Some)
            .map_err(|_| access_error()),
        // Some versions of Windows only expose a class-wide setting for desktop apps.
        None | Some(Access::NotDeclaredByApp) => {
            let status = DeviceAccessInformation::CreateFromDeviceClass(DeviceClass::VideoCapture)
                .and_then(|access| access.CurrentStatus());
            match status {
                Ok(DeviceAccessStatus::Allowed) => Ok(None),
                _ => Err(access_error()),
            }
        }
        _ => Err(access_error()),
    }
}

pub(super) async fn camera_access(app: &AppHandle, allow_prompt: bool) -> AppResult<()> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(check_or_request_access(allow_prompt));
    })
    .map_err(|_| access_error())?;
    if let Some(prompt) = rx.await.map_err(|_| access_error())?? {
        // Do not block the UI while Windows waits for the student's decision.
        let status = tokio::task::spawn_blocking(move || prompt.get())
            .await
            .map_err(|_| access_error())?
            .map_err(|_| access_error())?;
        if status != Access::Allowed {
            return Err(access_error());
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn webcam_policy(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let policy = state.session_manager.get_policy().await;
    Ok(serde_json::json!({
        "webcam": policy.webcam_enabled, "microphone": policy.enable_microphone,
        "usb": policy.usb_guard, "display": policy.monitor_guard,
        "processes": policy.block_processes, "keyboard": policy.lock_keyboard,
        "clipboard": policy.clear_clipboard, "clock": policy.integrity_check,
        "vm": policy.vm_detect, "capture": policy.exclude_from_capture,
    }))
}

#[tauri::command]
pub async fn webcam_accept(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    enabled: bool,
    microphone: bool,
) -> Result<(), String> {
    state
        .session_manager
        .accept_webcam_policy(&session_id, enabled, microphone, camera_access(&app, true))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn webcam_open_settings(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), &'static str> {
    if state.session_manager.state_for(&session_id).await != Some(SessionState::Joined)
        || !state.session_manager.get_policy().await.webcam_enabled
    {
        return Err("Session unavailable");
    }
    // SAFETY: all strings are constant, null-terminated Windows strings.
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("ms-settings:privacy-webcam"),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        return Err("Camera settings unavailable");
    }
    Ok(())
}

/// HUD can read or toggle visibility but cannot request images.
#[tauri::command]
pub async fn webcam_view(
    app: AppHandle,
    state: State<'_, AppState>,
    visible: Option<bool>,
) -> Result<Option<ViewStatus>, String> {
    let Some(feed) = state.session_manager.webcam_feed().await else {
        return Ok(None);
    };
    if let Some(visible) = visible {
        exam_window::set_preview(&app, &feed, visible)?;
    }
    Ok(Some(feed.status()))
}

/// Pull only the latest complete image + metadata, never broadcast webcam data.
#[tauri::command]
pub async fn webcam_next(state: State<'_, AppState>) -> Result<Option<Packet>, &'static str> {
    state
        .session_manager
        .webcam_feed()
        .await
        .ok_or("stopped")?
        .take()
}
