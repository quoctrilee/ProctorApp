// Session policy parsed from server response
use serde::{Deserialize, Serialize};

/// Policy returned by POST /api/v1/sessions/join
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Policy {
    /// Exams use local webcam analysis unless disabled. Consent is per session.
    #[serde(default = "webcam_default")]
    pub webcam_enabled: bool,
    /// Whether microphone audio monitoring is enabled
    #[serde(default)]
    pub enable_microphone: bool,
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
    /// Whether exam window content is protected from screen capture
    pub exclude_from_capture: bool,
    /// SHA-256 hash of emergency exit code (if configured)
    pub emergency_exit_code_sha256: Option<String>,
}

fn webcam_default() -> bool {
    true
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            webcam_enabled: webcam_default(),
            enable_microphone: false,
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
            exclude_from_capture: true,
            emergency_exit_code_sha256: None,
        }
    }
}

impl Policy {
    /// Parse from server JSON value.
    /// Supports both flat format (lock_keyboard, clear_clipboard...)
    /// and the nested policy format documented by the protocol.
    pub fn from_json(value: &serde_json::Value) -> Self {
        let default = Self::default();
        let webcam_enabled = match value.get("webcam") {
            Some(webcam) => webcam.get("enabled").and_then(serde_json::Value::as_bool).unwrap_or(false),
            None => value.get("webcam_enabled")
                .map_or(default.webcam_enabled, |flag| flag.as_bool().unwrap_or(false)),
        };

        let enable_microphone = match value["monitoring"].get("audio") {
            Some(audio) => audio["enabled"].as_bool().unwrap_or(false),
            None => value["enable_microphone"].as_bool().unwrap_or(false),
        };

        // Detect format: nested if it has "enforcement" or "navigation" key
        let is_nested = value.get("enforcement").is_some() || value.get("navigation").is_some();

        if is_nested {
            // Nested policy format
            let enforcement = &value["enforcement"];
            let navigation = &value["navigation"];
            let monitoring = &value["monitoring"];
            let preflight = &value["preflight"];

            let allowed_origins = navigation["allowed_origins"]
                .as_array()
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();

            let process_blacklist = monitoring["process"]["rules"]
                .as_array()
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_lowercase())).collect())
                .unwrap_or_default();


            Self {
                webcam_enabled,
                enable_microphone,
                lock_keyboard: enforcement["block_shortcuts"].as_bool().unwrap_or(default.lock_keyboard),
                clear_clipboard: enforcement["block_clipboard_in_exam"].as_bool().unwrap_or(default.clear_clipboard),
                block_processes: monitoring["process"]["enabled"].as_bool().unwrap_or(default.block_processes),
                monitor_guard: monitoring["display"]["enabled"].as_bool().unwrap_or(default.monitor_guard),
                usb_guard: monitoring["devices"]["usb"].as_bool().unwrap_or(default.usb_guard),
                max_monitors: preflight["require_single_display"].as_bool().unwrap_or(false)
                    .then_some(1).unwrap_or(default.max_monitors),
                allowed_origins,
                process_blacklist,
                vm_detect: monitoring["vm"]["enabled"].as_bool().unwrap_or(default.vm_detect),
                integrity_check: monitoring["time_integrity"].as_bool().unwrap_or(default.integrity_check),
                shortcuts: enforcement.get("blocked_shortcuts").cloned(),
                exclude_from_capture: enforcement["exclude_from_capture"].as_bool().unwrap_or(default.exclude_from_capture),
                emergency_exit_code_sha256: enforcement["emergency_exit_code_sha256"]
                    .as_str().map(|s| s.to_string()),
            }
        } else {
            // Flat format
            Self {
                webcam_enabled,
                enable_microphone,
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
                exclude_from_capture: value["exclude_from_capture"].as_bool().unwrap_or(default.exclude_from_capture),
                emergency_exit_code_sha256: value["emergency_exit_code_sha256"].as_str().map(|s| s.to_string()),
            }
        }
    }
}
