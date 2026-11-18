// Session policy parsed from server response
use serde::{Deserialize, Serialize};

/// Policy returned by POST /api/v1/sessions/join
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Policy {
    /// Whether lockdown keyboard hook is active
    pub lock_keyboard: bool,
    /// Whether clipboard is cleared on session start
    pub clear_clipboard: bool,
    /// Whether to block process blacklist
    pub block_processes: bool,
    /// Whether monitor count changes are flagged
    pub monitor_guard: bool,
    /// Whether USB device insertion is flagged
    pub usb_guard: bool,
    /// Maximum number of monitors allowed
    pub max_monitors: u32,
    /// URL patterns allowed in exam webview (empty = all allowed)
    pub allowed_origins: Vec<String>,
    /// Process names to block (lowercase)
    pub process_blacklist: Vec<String>,
    /// Whether VM detection is active
    pub vm_detect: bool,
    /// Whether integrity checks are active (debug detection)
    pub integrity_check: bool,
    /// Custom shortcut configuration JSON (null = use defaults)
    pub shortcuts: Option<serde_json::Value>,
    /// SHA-256 hash of emergency exit code (if configured)
    pub emergency_exit_code_sha256: Option<String>,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            lock_keyboard: true,
            clear_clipboard: true,
            block_processes: true,
            monitor_guard: true,
            usb_guard: true,
            max_monitors: 1,
            allowed_origins: vec![],
            process_blacklist: vec![],
            vm_detect: true,
            integrity_check: true,
            shortcuts: None,
            emergency_exit_code_sha256: None,
        }
    }
}

impl Policy {
    /// Parse from server JSON value
    pub fn from_json(value: &serde_json::Value) -> Self {
        let default = Self::default();
        Self {
            lock_keyboard: value["lock_keyboard"].as_bool().unwrap_or(default.lock_keyboard),
            clear_clipboard: value["clear_clipboard"].as_bool().unwrap_or(default.clear_clipboard),
            block_processes: value["block_processes"].as_bool().unwrap_or(default.block_processes),
            monitor_guard: value["monitor_guard"].as_bool().unwrap_or(default.monitor_guard),
            usb_guard: value["usb_guard"].as_bool().unwrap_or(default.usb_guard),
            max_monitors: value["max_monitors"].as_u64().unwrap_or(default.max_monitors as u64) as u32,
            allowed_origins: value["allowed_origins"]
                .as_array()
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default(),
            process_blacklist: value["process_blacklist"]
                .as_array()
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_lowercase())).collect())
                .unwrap_or_default(),
            vm_detect: value["vm_detect"].as_bool().unwrap_or(default.vm_detect),
            integrity_check: value["integrity_check"].as_bool().unwrap_or(default.integrity_check),
            shortcuts: value.get("shortcuts").cloned(),
            emergency_exit_code_sha256: value["emergency_exit_code_sha256"].as_str().map(|s| s.to_string()),
        }
    }
}
