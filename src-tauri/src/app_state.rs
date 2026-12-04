use std::sync::Arc;
use tokio::sync::Mutex;
use crate::config::AppConfig;
use crate::lockdown::LockdownManager;
use crate::session::manager::SessionManager;

/// Shared application state managed by Tauri
pub struct AppState {
    pub config: AppConfig,
    pub dev_mode: bool,
    pub data_dir: std::path::PathBuf,
    pub session_manager: Arc<SessionManager>,
    pub lockdown_manager: Arc<Mutex<LockdownManager>>,
}

impl AppState {
    pub fn new(config: AppConfig, data_dir: std::path::PathBuf) -> Self {
        let dev_mode = AppConfig::is_dev_mode();
        let session_manager = Arc::new(SessionManager::new(config.clone(), data_dir.clone()));
        let lockdown_manager = Arc::new(Mutex::new(LockdownManager::new(dev_mode)));
        Self {
            config,
            dev_mode,
            data_dir,
            session_manager,
            lockdown_manager,
        }
    }
}
