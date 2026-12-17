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
    "https://proctorapp-3rnw.onrender.com".into()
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
            let path = dir.join("resources").join("config.json");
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

        config.server_base_url = config.server_base_url.trim().trim_end_matches('/').to_string();
        config
    }

    /// Developer-only behavior requires an explicit opt-in on a debug binary.
    pub fn is_dev_mode() -> bool {
        cfg!(debug_assertions)
            && (matches!(std::env::var("PROCTOR_DEV").as_deref(), Ok("1" | "true"))
                || std::env::args().any(|arg| arg == "--dev"))
    }

    pub fn validate_server_url(&self) -> crate::error::AppResult<()> {
        use crate::error::AppError;
        let invalid = || AppError::Validation("Địa chỉ máy chủ phải dùng HTTPS hoặc HTTP trên máy cục bộ.".into());
        let url = url::Url::parse(&self.server_base_url).map_err(|_| invalid())?;
        let loopback = match url.host() {
            Some(url::Host::Domain(host)) => host == "localhost",
            Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
            Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
            None => false,
        };
        if url.host().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || !(url.scheme() == "https" || (self.allow_insecure_loopback && loopback && url.scheme() == "http"))
        {
            return Err(invalid());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_server_url_matches_bundled_api() {
        let bundled: AppConfig =
            serde_json::from_str(include_str!("../resources/config.json")).unwrap();
        assert_eq!(bundled.server_base_url, "https://proctorapp-3rnw.onrender.com");
        assert_eq!(AppConfig::default().server_base_url, bundled.server_base_url);
        bundled.validate_server_url().unwrap();
    }

    #[test]
    fn accepts_https_and_configured_http_loopback() {
        for endpoint in ["https://exam.example.com", "http://localhost:5001", "http://[::1]:5001"] {
            let config = AppConfig { server_base_url: endpoint.into(), ..AppConfig::default() };
            assert!(config.validate_server_url().is_ok(), "{endpoint}");
        }
        for endpoint in ["http://192.168.1.2:5001", "https://user:pw@exam.example.com", "https://exam.example.com#abc"] {
            let config = AppConfig { server_base_url: endpoint.into(), ..AppConfig::default() };
            assert!(config.validate_server_url().is_err(), "{endpoint}");
        }
        let config = AppConfig {
            server_base_url: "http://127.0.0.1:5001".into(),
            allow_insecure_loopback: false,
            ..AppConfig::default()
        };
        assert!(config.validate_server_url().is_err());
    }
}
