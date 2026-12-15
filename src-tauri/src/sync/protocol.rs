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
