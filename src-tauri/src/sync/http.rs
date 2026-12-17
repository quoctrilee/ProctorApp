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
        // Upload only files attached to our own acknowledged events, never a server-supplied path.
        if let Some(requested) = json["upload_seqs"].as_array() {
            let mut jobs = tokio::task::JoinSet::new();
            for event in events.iter().filter(|e| e.seq <= up_to_seq && requested.iter().any(|n| n == &e.seq)) {
                let endpoint = format!("{}/{}/evidence", url, event.seq);
                let client = self.client.clone();
                let token = self.token.clone();
                let event = event.clone();
                jobs.spawn(async move {
                    if let Err(err) = upload_file(client, endpoint, token, &event).await {
                        tracing::warn!(seq = event.seq, %err, "Evidence upload failed");
                    }
                });
            }
            while jobs.join_next().await.is_some() {}
        }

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

async fn upload_file(client: Client, url: String, token: String, event: &Event) -> anyhow::Result<()> {
    use sha2::{Digest, Sha256};
    let (folder, file, hash, mime, suffix) = match (event.event_type.as_str(), event.source) {
        ("WEBCAM_DETECTED", crate::events::model::EventSource::App) =>
            ("webcam-evidence", "image_path", "image_sha256", "image/jpeg", ".jpg"),
        ("AUDIO_SPEECH_DETECTED", crate::events::model::EventSource::Audio)
            if event.payload["upload_evidence"] == true =>
            ("audio-clips", "clip_path", "clip_sha256", "audio/wav", ".wav"),
        _ => anyhow::bail!("Unsupported evidence"),
    };
    let name = event.payload[file].as_str().unwrap_or_default();
    anyhow::ensure!(name.strip_suffix(suffix).is_some_and(|s| !s.is_empty() &&
        s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'_')));
    let path = dirs_next::data_local_dir().ok_or_else(|| anyhow::anyhow!("Missing data directory"))?
        .join("ProctorApp/data").join(folder).join(name);
    let meta = tokio::fs::symlink_metadata(&path).await?;
    anyhow::ensure!(meta.is_file() && meta.len() <= 1_048_576);
    let bytes = tokio::fs::read(&path).await?;
    anyhow::ensure!(event.payload[hash] == hex::encode(Sha256::digest(&bytes)));
    for attempt in 0..2 {
        let reply = client.put(&url).bearer_auth(&token).header("Content-Type", mime)
            .body(bytes.clone()).send().await.and_then(|r| r.error_for_status());
        match reply {
            Ok(_) => {
                if suffix == ".jpg" { let _ = tokio::fs::remove_file(&path).await; }
                return Ok(());
            }
            Err(err) if attempt == 1 || err.status().is_some_and(|s| s.is_client_error()) => return Err(err.into()),
            Err(_) => tokio::time::sleep(std::time::Duration::from_millis(300)).await,
        }
    }
    Ok(())
}
