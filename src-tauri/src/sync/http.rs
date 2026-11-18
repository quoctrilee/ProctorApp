// HTTP fallback sync implementation
// Used when WebSocket has failed 3 consecutive times but HTTP /health is reachable

use reqwest::Client;
use crate::events::model::Event;
use crate::error::{AppError, AppResult};

pub struct HttpFallback {
    client: Client,
    base_url: String,
    token: String,
    session_id: String,
}

impl HttpFallback {
    pub fn new(client: Client, base_url: String, token: String, session_id: String) -> Self {
        Self { client, base_url, token, session_id }
    }

    /// Check if the server is reachable
    pub async fn health_check(&self) -> bool {
        let url = format!("{}/health", self.base_url);
        matches!(
            self.client.get(&url).timeout(std::time::Duration::from_secs(5)).send().await,
            Ok(r) if r.status().is_success()
        )
    }

    /// Send a batch of events via HTTP POST
    pub async fn send_events(&self, events: &[Event]) -> AppResult<u64> {
        let url = format!("{}/api/v1/sessions/{}/events", self.base_url, self.session_id);
        let body = serde_json::json!({ "events": events });

        let resp = self.client
            .post(&url)
            .bearer_auth(&self.token)
            .json(&body)
            .timeout(std::time::Duration::from_secs(30))
            .send()
            .await?;

        if resp.status() == 401 {
            return Err(AppError::Unauthorized);
        }
        if resp.status() == 409 {
            // SEQ_GAP — handled by caller
            let json: serde_json::Value = resp.json().await
                .map_err(|e| AppError::Network(e.to_string()))?;
            let expected = json["expected_seq"].as_u64().unwrap_or(0);
            return Err(AppError::Server(format!("SEQ_GAP:{}", expected)));
        }
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::Server(text));
        }

        let json: serde_json::Value = resp.json().await
            .map_err(|e| AppError::Network(e.to_string()))?;
        let up_to_seq = json["up_to_seq"].as_u64().unwrap_or(0);
        Ok(up_to_seq)
    }

    /// POST /sessions/:id/finish
    pub async fn finish(&self, reason: &str, last_seq: u64, ended_at_ms: u64) -> AppResult<()> {
        let url = format!("{}/api/v1/sessions/{}/finish", self.base_url, self.session_id);
        let body = serde_json::json!({
            "reason": reason,
            "last_seq": last_seq,
            "ended_at_ms": ended_at_ms,
        });

        let resp = self.client
            .post(&url)
            .bearer_auth(&self.token)
            .json(&body)
            .timeout(std::time::Duration::from_secs(30))
            .send()
            .await?;

        if resp.status() == 409 {
            // INCOMPLETE — caller must send more events first
            let json: serde_json::Value = resp.json().await
                .map_err(|e| AppError::Network(e.to_string()))?;
            let expected = json["expected_seq"].as_u64().unwrap_or(0);
            return Err(AppError::Server(format!("INCOMPLETE:{}", expected)));
        }
        if !resp.status().is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::Server(text));
        }
        Ok(())
    }
}
