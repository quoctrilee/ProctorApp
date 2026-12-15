use serde::Serialize;
use tauri::State;
use ts_rs::TS;

use crate::app_state::AppState;

#[derive(Debug, Serialize, Clone, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct AppInfo {
    pub app_version: String,
    pub dev_mode: bool,
    pub server_base_url: String,
    pub os_build: String,
    pub unsynced_events: u64,
}

fn get_os_build() -> String {
    // Try to get Windows version from registry
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let output = std::process::Command::new("cmd")
            .args(["/c", "ver"])
            .creation_flags(0x08000000)
            .output();
        if let Ok(o) = output {
            return String::from_utf8_lossy(&o.stdout).trim().to_string();
        }
    }
    "unknown".into()
}

#[tauri::command]
pub async fn app_get_info(state: State<'_, AppState>) -> Result<AppInfo, String> {
    Ok(AppInfo {
        app_version: env!("CARGO_PKG_VERSION").into(),
        dev_mode: state.dev_mode,
        server_base_url: state.config.server_base_url.clone(),
        os_build: get_os_build(),
        unsynced_events: state.session_manager.get_sync_status().await.pending,
    })
}

/// Exit the application cleanly (allowed when not actively locked inside an exam).
#[tauri::command]
pub async fn app_exit(
    state: State<'_, AppState>,
    app_handle: tauri::AppHandle,
) -> Result<(), String> {
    if let Some(crate::session::state::SessionState::InProgress) =
        state.session_manager.get_state().await
    {
        return Err("Cannot exit while exam is in progress".into());
    }
    state.lockdown_manager.lock().await.disengage();
    app_handle.exit(0);
    Ok(())
}
