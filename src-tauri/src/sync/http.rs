use reqwest::Client;
use serde::Deserialize;
use crate::events::model::Event;
use crate::error::{AppError, AppResult};

pub struct HttpFallback {
    pub evidence_stop: tokio_util::sync::CancellationToken,
    client: Client,
    base_url: String,
    token: String,
    session_id: String,
}

#[derive(Deserialize)]
pub struct DashboardMessage {
    pub id: String,
    pub level: String,
    pub text: String,
}

#[derive(Deserialize)]
pub struct HeartbeatReply {
    #[serde(default)]
    pub start: bool,
    pub exam_url: Option<String>,
    pub admission: Option<String>,
    pub capture_evidence: Option<bool>,
    pub end: bool,
    pub messages: Vec<DashboardMessage>,
    pub policy: Option<serde_json::Value>,
}

impl HttpFallback {
    pub fn new(client: Client, base_url: String, token: String, session_id: String) -> Self {
        Self { client, base_url, token, session_id, evidence_stop: Default::default() }
    }

    pub async fn heartbeat(&self, state: &str, acked_messages: &[String]) -> AppResult<HeartbeatReply> {
        let response = self.client
            .post(format!("{}/api/v1/sessions/{}/heartbeat", self.base_url, self.session_id))
            .bearer_auth(&self.token)
            .json(&serde_json::json!({ "state": state, "acked_messages": acked_messages }))
            .send().await?
            .error_for_status()?;
        let reply: HeartbeatReply = response.json().await?;
        if reply.capture_evidence == Some(false) {
            self.evidence_stop.cancel();
        }
        Ok(reply)
    }

    /// Send a batch of events via HTTP POST
    pub async fn send_events(&self, events: &[Event]) -> AppResult<u64> {
        let url = format!("{}/api/v1/sessions/{}/events", self.base_url, self.session_id);
        let count = events.len();
        let first_seq = events.first().map(|e| e.seq).unwrap_or(0);
        let last_seq_in = events.last().map(|e| e.seq).unwrap_or(0);

        tracing::info!(
            session_id = %self.session_id,
            count = count,
            first_seq = first_seq,
            last_seq = last_seq_in,
            url = %url,
            "Sending events to backend"
        );

        let body = serde_json::json!({ "events": events });

        let resp = self.client
            .post(&url)
            .bearer_auth(&self.token)
            .json(&body)
            .send()
            .await?;

        let status = resp.status();

        if status == 401 {
            tracing::warn!(session_id = %self.session_id, "Backend rejected events: 401 Unauthorized");
            return Err(AppError::Unauthorized);
        }
        if status == 409 {
            // SEQ_GAP — handled by caller
            let json: serde_json::Value = resp.json().await
                .map_err(|e| AppError::Network(e.to_string()))?;
            let expected = json["expected_seq"].as_u64().unwrap_or(0);
            tracing::warn!(
                session_id = %self.session_id,
                expected_seq = expected,
                "Backend reported SEQ_GAP"
            );
            return Err(AppError::Server(format!("SEQ_GAP:{}", expected)));
        }
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            tracing::error!(
                session_id = %self.session_id,
                http_status = %status,
                body = %text,
                "Backend rejected events batch"
            );
            return Err(AppError::Server(text));
        }

        let json: serde_json::Value = resp.json().await
            .map_err(|e| AppError::Network(e.to_string()))?;
        if json["capture_evidence"] == false {
            self.evidence_stop.cancel();
        }
        let up_to_seq = json["up_to_seq"].as_u64().unwrap_or(0);

        tracing::info!(
            session_id = %self.session_id,
            count = count,
            up_to_seq = up_to_seq,
            "Events accepted by backend"
        );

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
