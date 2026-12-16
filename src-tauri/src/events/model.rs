use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Severity levels for events
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "../../src/bindings/")]
pub enum Severity {
    Info,
    Low,
    Medium,
    Warning,
    High,
    Critical,
}

/// Event source
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "../../src/bindings/")]
pub enum EventSource {
    App,
    Webview,
    Os,
    Audio,
}

/// A raw event from a producer (monitor, bridge, session manager)
/// before being assigned seq/hash by the pipeline
#[derive(Debug, Clone)]
pub struct RawEvent {
    pub event_type: String,
    pub source: EventSource,
    pub severity: Severity,
    pub ts: u64,
    pub mono_ms: u64,
    pub payload: serde_json::Value,
    /// Optional key for throttling: (type, key) window deduplication
    pub throttle_key: Option<String>,
}

impl RawEvent {
    pub fn new(
        event_type: impl Into<String>,
        source: EventSource,
        severity: Severity,
        payload: serde_json::Value,
        throttle_key: Option<String>,
    ) -> Self {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        Self {
            event_type: event_type.into(),
            source,
            severity,
            ts,
            mono_ms: ts,
            payload,
            throttle_key,
        }
    }
}

/// A fully processed event with seq and hash, ready for storage and sync
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    pub session_id: String,
    pub seq: u64,
    #[serde(rename = "type")]
    pub event_type: String,
    pub source: EventSource,
    pub severity: Severity,
    pub ts: u64,
    pub mono_ms: u64,
    pub payload: serde_json::Value,
    pub prev_hash: String,
    pub hash: String,
}

/// Summary of a recorded event, emitted to the UI via "event-recorded" Tauri event
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct EventSummary {
    pub seq: u64,
    #[serde(rename = "type")]
    pub event_type: String,
    pub severity: Severity,
    pub ts: u64,
}
