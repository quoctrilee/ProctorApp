use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Connection status for the sync service, emitted to UI via "sync-status" event
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct SyncStatus {
    pub connection: SyncConnection,
    pub pending: u64,
    pub last_ack_at: Option<u64>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../src/bindings/")]
pub enum SyncConnection {
    Offline,
    Connecting,
    Online,
    HttpFallback,
}

/// Messages from server over WebSocket
#[derive(Debug, Clone, Deserialize)]
pub struct WsServerMessage {
    #[serde(rename = "type")]
    pub msg_type: String,
    pub id: String,
    pub ts: u64,
    pub payload: serde_json::Value,
}

/// Messages sent to SessionManager from SyncService (commands from server)
#[derive(Debug, Clone)]
pub enum ServerCommand {
    StartExam,
    EndSession,
    Message { text: String },
    Warn { text: String },
    PolicyUpdate { policy: serde_json::Value },
}
