// WebView postMessage security bridge
// Validates 128-bit token, size <= 4KB, allowed types, rate limiting, and maps to RawEvents

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

use crate::events::model::{EventSource, RawEvent, Severity};
use crate::events::pipeline::now_ms;

pub const MAX_PAYLOAD_BYTES: usize = 4096;
pub const MAX_MESSAGES_PER_SEC: u32 = 30;

#[derive(Clone)]
pub struct BridgeConfig {
    pub block_clipboard: bool,
    pub block_context_menu: bool,
    pub block_print: bool,
    pub block_file_drop: bool,
    pub blocked_keys: Vec<String>,
    pub anomaly_enabled: bool,
    pub anomaly_window_keys: usize,
    pub anomaly_max_avg_interval_ms: f64,
}

impl Default for BridgeConfig {
    fn default() -> Self {
        Self {
            block_clipboard: true,
            block_context_menu: true,
            block_print: true,
            block_file_drop: true,
            blocked_keys: vec![
                "F12".into(),
                "Ctrl+Shift+I".into(),
                "Ctrl+U".into(),
                "Ctrl+P".into(),
                "Ctrl+S".into(),
                "F5".into(),
                "Ctrl+R".into(),
            ],
            anomaly_enabled: true,
            anomaly_window_keys: 10,
            anomaly_max_avg_interval_ms: 30.0,
        }
    }
}

struct RateLimiter {
    counts: HashMap<String, (u64, u32)>, // type -> (second_timestamp, count)
}

impl RateLimiter {
    fn new() -> Self {
        Self {
            counts: HashMap::new(),
        }
    }

    fn check_and_inc(&mut self, msg_type: &str) -> bool {
        let now_sec = now_ms() / 1000;
        let entry = self.counts.entry(msg_type.to_string()).or_insert((now_sec, 0));
        if entry.0 != now_sec {
            entry.0 = now_sec;
            entry.1 = 1;
            true
        } else {
            if entry.1 >= MAX_MESSAGES_PER_SEC {
                false
            } else {
                entry.1 += 1;
                true
            }
        }
    }
}

pub struct WebviewBridge {
    channel_token: String,
    rate_limiter: Arc<Mutex<RateLimiter>>,
}

impl WebviewBridge {
    pub fn new() -> Self {
        Self {
            channel_token: Uuid::now_v7().to_string().replace('-', ""),
            rate_limiter: Arc::new(Mutex::new(RateLimiter::new())),
        }
    }

    pub fn token(&self) -> &str {
        &self.channel_token
    }

    /// Generate the full init script with token and config substituted
    pub fn build_init_script(&self, config: &BridgeConfig) -> String {
        let template = include_str!("init_script.js");
        let cfg_json = serde_json::json!({
            "blockClipboard": config.block_clipboard,
            "blockContextMenu": config.block_context_menu,
            "blockPrint": config.block_print,
            "blockFileDrop": config.block_file_drop,
            "blockedKeys": config.blocked_keys,
            "anomaly": {
                "enabled": config.anomaly_enabled,
                "windowKeys": config.anomaly_window_keys,
                "maxAvgIntervalMs": config.anomaly_max_avg_interval_ms,
            }
        });

        template
            .replace("__TOKEN__", &self.channel_token)
            .replace("__CFG__", &cfg_json.to_string())
    }

    /// Process a message received from window.chrome.webview.postMessage
    pub fn handle_message(&self, raw_str: &str) -> Option<RawEvent> {
        if raw_str.len() > MAX_PAYLOAD_BYTES {
            tracing::warn!("WebView bridge: rejected message exceeding 4KB");
            return None;
        }

        let parsed: serde_json::Value = serde_json::from_str(raw_str).ok()?;
        let token = parsed["t"].as_str()?;
        if token != self.channel_token {
            tracing::warn!("WebView bridge: rejected message with invalid token");
            return None;
        }

        let msg_type = parsed["type"].as_str()?;
        let ts = parsed["ts"].as_u64().unwrap_or_else(now_ms);
        let payload = parsed.get("payload").cloned().unwrap_or(serde_json::json!({}));

        // Rate limit check
        {
            let mut limiter = self.rate_limiter.lock().ok()?;
            if !limiter.check_and_inc(msg_type) {
                tracing::warn!(msg_type = msg_type, "WebView bridge: rate limit exceeded");
                return None;
            }
        }

        let (event_type, severity) = match msg_type {
            "PAGE_READY" => ("EXAM_PAGE_LOADED", Severity::Info),
            "PAGE_VISIBILITY_CHANGED" => ("WEBVIEW_VISIBILITY_CHANGED", Severity::Warning),
            "CLIPBOARD_BLOCKED" => ("CLIPBOARD_BLOCKED", Severity::Warning),
            "CONTEXT_MENU_BLOCKED" => ("CONTEXT_MENU_BLOCKED", Severity::Info),
            "PRINT_ATTEMPT" => ("PRINT_ATTEMPT", Severity::Warning),
            "FILE_DROP_BLOCKED" => ("FILE_DROP_BLOCKED", Severity::Warning),
            "KEY_BLOCKED" => ("SHORTCUT_BLOCKED", Severity::Warning),
            "INPUT_ANOMALY" => ("INPUT_ANOMALY", Severity::Warning),
            "MOUSE_LEFT_WINDOW" => ("MOUSE_LEFT_WINDOW", Severity::Info),
            "PAGE_NAVIGATED" => ("WEBVIEW_NAVIGATED", Severity::Info),
            _ => {
                tracing::debug!(msg_type = msg_type, "Unknown webview message type");
                return None;
            }
        };

        Some(RawEvent {
            event_type: event_type.to_string(),
            source: EventSource::Webview,
            severity,
            ts,
            mono_ms: now_ms(),
            payload,
            throttle_key: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_message_parsing() {
        let bridge = WebviewBridge::new();
        let token = bridge.token();

        let raw = serde_json::json!({
            "t": token,
            "type": "PAGE_READY",
            "ts": 1700000000000u64,
            "payload": { "href": "https://exam.vku.udn.vn" }
        })
        .to_string();

        let event = bridge.handle_message(&raw);
        assert!(event.is_some());
        let event = event.unwrap();
        assert_eq!(event.event_type, "EXAM_PAGE_LOADED");
        assert_eq!(event.source, EventSource::Webview);
        assert_eq!(event.severity, Severity::Info);
    }

    #[test]
    fn test_invalid_token_rejected() {
        let bridge = WebviewBridge::new();
        let raw = serde_json::json!({
            "t": "bad-token",
            "type": "PAGE_READY",
            "payload": {}
        })
        .to_string();

        assert!(bridge.handle_message(&raw).is_none());
    }

    #[test]
    fn test_rate_limiting() {
        let bridge = WebviewBridge::new();
        let token = bridge.token();

        for i in 0..MAX_MESSAGES_PER_SEC {
            let raw = serde_json::json!({
                "t": token,
                "type": "KEY_BLOCKED",
                "payload": { "combo": "F12" }
            })
            .to_string();
            assert!(bridge.handle_message(&raw).is_some(), "Message {} should pass", i);
        }

        // Exceeded limit:
        let raw = serde_json::json!({
            "t": token,
            "type": "KEY_BLOCKED",
            "payload": { "combo": "F12" }
        })
        .to_string();
        assert!(bridge.handle_message(&raw).is_none(), "Exceeded message should be rejected");
    }
}
