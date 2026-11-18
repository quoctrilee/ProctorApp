use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    #[serde(default = "default_server_url")]
    pub server_base_url: String,
    #[serde(default)]
    pub allow_insecure_loopback: bool,
    #[serde(default = "default_log_level")]
    pub log_level: String,
}

fn default_server_url() -> String {
    "http://127.0.0.1:8787".into()
}

fn default_log_level() -> String {
    "info".into()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            server_base_url: default_server_url(),
            allow_insecure_loopback: true,
            log_level: default_log_level(),
        }
    }
}

impl AppConfig {
    /// Load config with priority: CLI args > env vars > user config > bundled config
    pub fn load(resource_dir: Option<PathBuf>) -> Self {
        let mut config = Self::default();

        // Try bundled config from resources
        if let Some(ref dir) = resource_dir {
            let path = dir.join("config.json");
            if let Ok(content) = std::fs::read_to_string(&path) {
                if let Ok(parsed) = serde_json::from_str::<AppConfig>(&content) {
                    config = parsed;
                }
            }
        }

        // User config overrides
        if let Some(app_data) = dirs_next::config_dir() {
            let path = app_data.join("ProctorApp").join("config.json");
            if let Ok(content) = std::fs::read_to_string(&path) {
                if let Ok(parsed) = serde_json::from_str::<AppConfig>(&content) {
                    config = parsed;
                }
            }
        }

        // Env vars override
        if let Ok(url) = std::env::var("PROCTOR_SERVER_URL") {
            config.server_base_url = url;
        }
        if let Ok(level) = std::env::var("PROCTOR_LOG") {
            config.log_level = level;
        }

        // CLI args override
        let args: Vec<String> = std::env::args().collect();
        for i in 0..args.len() {
            if args[i] == "--server" {
                if let Some(url) = args.get(i + 1) {
                    config.server_base_url = url.clone();
                }
            }
        }

        config
    }

    pub fn is_dev_mode() -> bool {
        // Always dev mode in debug builds
        if cfg!(debug_assertions) {
            return true;
        }
        // Check env var
        std::env::var("PROCTOR_DEV").map_or(false, |v| v == "1" || v == "true")
            || std::env::args().any(|a| a == "--dev")
    }
}
