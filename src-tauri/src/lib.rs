pub mod app_state;
pub mod commands;
pub mod config;
pub mod error;
pub mod events;
pub mod lockdown;
pub mod monitors;
pub mod platform;
pub mod session;
pub mod store;
pub mod sync;
pub mod webview;

use app_state::AppState;
use config::AppConfig;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tauri::{Emitter, Manager};

/// Parse deep link URL to extract exam code
/// Supports: proctor://join/EXAM-123, proctor://EXAM-123
fn parse_deep_link(url: &str) -> Option<String> {
    let path = url.strip_prefix("proctor://")?;
    let code = path.strip_prefix("join/").unwrap_or(path).trim_end_matches('/');
    if code.is_empty()
        || code.len() > 32
        || !code.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        return None;
    }
    Some(code.to_owned())
}

#[tauri::command]
fn startup_exam_code() -> Option<String> {
    std::env::args().skip(1).find_map(|arg| parse_deep_link(&arg))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Setup logging
    let log_dir = dirs_next::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("ProctorApp")
        .join("logs");
    std::fs::create_dir_all(&log_dir).ok();

    let file_appender = tracing_appender::rolling::daily(&log_dir, "proctor.log");
    let (non_blocking, _guard) = tracing_appender::non_blocking(file_appender);

    let log_level = std::env::var("PROCTOR_LOG").unwrap_or_else(|_| "info".into());
    let env_filter = tracing_subscriber::EnvFilter::try_new(&log_level)
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));

    tracing_subscriber::fmt()
        .with_env_filter(env_filter)
        .with_writer(non_blocking)
        .with_ansi(false)
        .init();

    let dev_mode = AppConfig::is_dev_mode();
    if dev_mode {
        tracing::warn!("Dev Mode is ENABLED - lockdown features are disabled");
    }

    tracing::info!(
        dev_mode = dev_mode,
        version = env!("CARGO_PKG_VERSION"),
        "ProctorApp starting"
    );

    // Ensure data directory exists
    let data_dir = dirs_next::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("ProctorApp")
        .join("data");
    std::fs::create_dir_all(&data_dir).ok();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // Bring existing window to front when user tries to open a second instance
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
                let _ = window.unminimize();
            }

            // Handle deep link when app is already running
            if let Some(code) = args.iter().skip(1).find_map(|arg| parse_deep_link(arg)) {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.emit("deep-link", code);
                }
            }
        }))
        .setup(move |app| {
            let config = AppConfig::load(app.path().resource_dir().ok());
            app.manage(AppState::new(config, data_dir));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app::app_get_info,
            commands::app::app_exit,
            startup_exam_code,
            commands::session::session_join,
            commands::session::session_cancel,
            commands::session::preflight_run,
            commands::webcam::webcam_policy,
            commands::webcam::webcam_accept,
            commands::webcam::webcam_open_settings,
            commands::webcam::webcam_view,
            commands::webcam::webcam_next,
            commands::session::audio_status,
            commands::session::session_finish,
            commands::session::session_get_state,
            commands::session::session_get_snapshot,
            commands::session::session_get_recovery,
            commands::session::session_resume,
            commands::session::session_discard,
            commands::session::emergency_exit,
            commands::session::session_reload_exam,
            commands::session::sync_get_status,
            commands::session::sync_retry_now,
            commands::session::debug_list_events,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    let shutdown_started = Arc::new(AtomicBool::new(false));
    let shutdown_complete = Arc::new(AtomicBool::new(false));
    app.run(move |app_handle, event| {
        if let tauri::RunEvent::ExitRequested { api, .. } = event {
            if !shutdown_complete.load(Ordering::Acquire) {
                api.prevent_exit();
                if !shutdown_started.swap(true, Ordering::AcqRel) {
                    let session_manager = app_handle.state::<AppState>().session_manager.clone();
                    let lockdown_manager = app_handle.state::<AppState>().lockdown_manager.clone();
                    let app_handle = app_handle.clone();
                    let shutdown_complete = shutdown_complete.clone();
                    tauri::async_runtime::spawn(async move {
                        // Disengage lockdown first so user is never trapped
                        lockdown_manager.lock().await.disengage();

                        if let Err(error) = session_manager.shutdown().await {
                            tracing::error!(%error, "Failed to finish session during application shutdown");
                        }
                        shutdown_complete.store(true, Ordering::Release);
                        app_handle.exit(0);
                    });
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::parse_deep_link;

    #[test]
    fn parses_only_proctor_links_with_exam_codes() {
        assert_eq!(parse_deep_link("proctor://join/EXAM-ABC/").as_deref(), Some("EXAM-ABC"));
        assert_eq!(parse_deep_link("proctor://EXAM-ABC").as_deref(), Some("EXAM-ABC"));
        assert_eq!(parse_deep_link("proctor://join/EXAM?redirect=other"), None);
        assert_eq!(parse_deep_link("https://example.com/join/EXAM"), None);
        assert_eq!(parse_deep_link("proctor://join/"), None);
    }
}
