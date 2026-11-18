// WebSocket connection for sync service

use futures_util::{SinkExt, StreamExt};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

use crate::events::model::Event;
use crate::error::AppResult;
use crate::sync::protocol::{ServerCommand, SyncConnection, SyncStatus, WsServerMessage};

pub type WsCommandTx = mpsc::Sender<ServerCommand>;

/// Result of one WS session: how many events were acked
pub struct WsResult {
    pub last_seq_received: u64,
}

/// Open a WebSocket connection and drive the sync loop.
/// Returns when the connection closes (error or server disconnect).
pub async fn run_ws_session(
    ws_url: &str,
    token: &str,
    session_id: &str,
    app_version: &str,
    last_seq_sent: u64,
    heartbeat_interval_ms: u64,
    event_rx: &mut mpsc::Receiver<Vec<Event>>,
    command_tx: &WsCommandTx,
    on_status: impl Fn(SyncStatus),
    on_ack: impl Fn(u64), // called with up_to_seq
) -> AppResult<u64> {
    // Build URL with session_id query param
    let full_url = format!("{}?session_id={}", ws_url, session_id);

    // Build request with Authorization header
    let request = tokio_tungstenite::tungstenite::client::IntoClientRequest::into_client_request(&full_url)
        .map_err(|e| crate::error::AppError::Network(e.to_string()))?;

    // We need to inject the auth header - build manually
    let mut req = request;
    req.headers_mut().insert(
        "Authorization",
        format!("Bearer {}", token).parse().map_err(|e: reqwest::header::InvalidHeaderValue| {
            crate::error::AppError::Internal(e.to_string())
        })?,
    );

    let (ws_stream, _) = tokio_tungstenite::connect_async(req)
        .await
        .map_err(|e| crate::error::AppError::Network(e.to_string()))?;

    let (mut write, mut read) = ws_stream.split();

    // Send hello
    let hello = serde_json::json!({
        "type": "hello",
        "id": Uuid::now_v7().to_string(),
        "ts": now_ms(),
        "payload": {
            "app_version": app_version,
            "last_seq_sent": last_seq_sent,
        }
    });
    write.send(Message::Text(hello.to_string().into())).await
        .map_err(|e| crate::error::AppError::Network(e.to_string()))?;

    on_status(SyncStatus {
        connection: SyncConnection::Connecting,
        pending: 0,
        last_ack_at: None,
        last_error: None,
    });

    let mut last_seq_received = 0u64;
    let mut heartbeat_interval = tokio::time::interval(
        std::time::Duration::from_millis(heartbeat_interval_ms)
    );

    loop {
        tokio::select! {
            msg = read.next() => {
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(server_msg) = serde_json::from_str::<WsServerMessage>(&text) {
                            match server_msg.msg_type.as_str() {
                                "hello_ack" => {
                                    let lsr = server_msg.payload["last_seq_received"]
                                        .as_u64().unwrap_or(0);
                                    last_seq_received = lsr;
                                    let hi_ms = server_msg.payload["heartbeat_interval_ms"]
                                        .as_u64().unwrap_or(heartbeat_interval_ms);
                                    on_ack(lsr);
                                    on_status(SyncStatus {
                                        connection: SyncConnection::Online,
                                        pending: 0,
                                        last_ack_at: Some(now_ms()),
                                        last_error: None,
                                    });
                                    heartbeat_interval = tokio::time::interval(
                                        std::time::Duration::from_millis(hi_ms)
                                    );
                                }
                                "events_ack" => {
                                    let up_to = server_msg.payload["up_to_seq"]
                                        .as_u64().unwrap_or(0);
                                    last_seq_received = last_seq_received.max(up_to);
                                    on_ack(up_to);
                                    on_status(SyncStatus {
                                        connection: SyncConnection::Online,
                                        pending: 0,
                                        last_ack_at: Some(now_ms()),
                                        last_error: None,
                                    });
                                }
                                "command" => {
                                    let action = server_msg.payload["action"]
                                        .as_str().unwrap_or("").to_string();
                                    let text = server_msg.payload["text"]
                                        .as_str().map(|s| s.to_string());
                                    let cmd = match action.as_str() {
                                        "start_exam" => Some(ServerCommand::StartExam),
                                        "end_session" => Some(ServerCommand::EndSession),
                                        "message" => Some(ServerCommand::Message {
                                            text: text.unwrap_or_default()
                                        }),
                                        "warn" => Some(ServerCommand::Warn {
                                            text: text.unwrap_or_default()
                                        }),
                                        _ => None,
                                    };
                                    if let Some(cmd) = cmd {
                                        let _ = command_tx.try_send(cmd);
                                    }
                                }
                                "policy_update" => {
                                    if let Some(policy) = server_msg.payload.get("policy").cloned() {
                                        let _ = command_tx.try_send(ServerCommand::PolicyUpdate { policy });
                                    }
                                }
                                "error" => {
                                    let fatal = server_msg.payload["fatal"].as_bool().unwrap_or(false);
                                    let code = server_msg.payload["code"].as_str().unwrap_or("UNKNOWN");
                                    tracing::error!("WS server error: {} fatal={}", code, fatal);
                                    if fatal {
                                        return Err(crate::error::AppError::Unauthorized);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => {
                        tracing::info!("WS connection closed");
                        break;
                    }
                    Some(Err(e)) => {
                        return Err(crate::error::AppError::Network(e.to_string()));
                    }
                    _ => {}
                }
            }

            Some(events) = event_rx.recv() => {
                if events.is_empty() { continue; }
                let msg = serde_json::json!({
                    "type": "events",
                    "id": Uuid::now_v7().to_string(),
                    "ts": now_ms(),
                    "payload": { "events": events }
                });
                if let Err(e) = write.send(Message::Text(msg.to_string().into())).await {
                    return Err(crate::error::AppError::Network(e.to_string()));
                }
            }

            _ = heartbeat_interval.tick() => {
                let hb = serde_json::json!({
                    "type": "heartbeat",
                    "id": Uuid::now_v7().to_string(),
                    "ts": now_ms(),
                    "payload": {
                        "last_seq": last_seq_received,
                        "state": "IN_PROGRESS",
                        "pending": 0,
                        "foreground_ok": true,
                        "uptime_ms": 0,
                    }
                });
                if let Err(e) = write.send(Message::Text(hb.to_string().into())).await {
                    return Err(crate::error::AppError::Network(e.to_string()));
                }
            }
        }
    }

    Ok(last_seq_received)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
