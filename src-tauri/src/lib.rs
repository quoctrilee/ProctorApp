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
use tauri::Manager;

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

    // Load config
    let config = AppConfig::load(None);
    tracing::info!(
        server = %config.server_base_url,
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

    let app_state = AppState::new(config, data_dir);

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // Bring existing window to front when user tries to open a second instance
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
                let _ = window.unminimize();
            }
        }))
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            commands::app::app_get_info,
            commands::session::session_join,
            commands::session::session_cancel,
            commands::session::preflight_run,
            commands::session::session_start,
            commands::session::session_finish,
            commands::session::session_get_state,
            commands::session::session_get_recovery,
            commands::session::session_resume,
            commands::session::session_discard,
            commands::session::emergency_exit,
            commands::session::session_reload_exam,
            commands::session::sync_get_status,
            commands::session::sync_retry_now,
            commands::session::debug_list_events,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
