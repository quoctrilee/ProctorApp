use rusqlite::{params, Connection};

use crate::{
    error::AppResult,
    events::model::Event,
};

/// Outbox status values
pub const STATUS_PENDING: &str = "PENDING";
pub const STATUS_SENT: &str = "SENT";

/// Insert an event into the outbox AND update session.last_seq/last_hash
/// in a single transaction.
pub fn insert_event(conn: &Connection, event: &Event) -> AppResult<()> {
    let payload_str = serde_json::to_string(&event.payload)?;
    let source_str = serde_json::to_string(&event.source)?.trim_matches('"').to_string();
    let severity_str = serde_json::to_string(&event.severity)?.trim_matches('"').to_string();

    conn.execute(
        r#"
        INSERT INTO event_outbox
            (session_id, seq, id, type, source, severity, ts, mono_ms, payload,
             prev_hash, hash, status, attempts)
        VALUES
            (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'PENDING', 0)
        "#,
        params![
            event.session_id,
            event.seq,
            event.id,
            event.event_type,
            source_str,
            severity_str,
            event.ts as i64,
            event.mono_ms as i64,
            payload_str,
            event.prev_hash,
            event.hash,
        ],
    )?;

    conn.execute(
        "UPDATE session SET last_seq = ?1, last_hash = ?2 WHERE id = ?3",
        params![event.seq as i64, event.hash, event.session_id],
    )?;

    Ok(())
}

/// Insert event + update session in a single atomic transaction.
pub fn insert_event_tx(conn: &mut Connection, event: &Event) -> AppResult<()> {
    let tx = conn.transaction()?;
    {
        let payload_str = serde_json::to_string(&event.payload)?;
        let source_str = serde_json::to_string(&event.source)?.trim_matches('"').to_string();
        let severity_str = serde_json::to_string(&event.severity)?.trim_matches('"').to_string();

        tx.execute(
            r#"
            INSERT INTO event_outbox
                (session_id, seq, id, type, source, severity, ts, mono_ms, payload,
                 prev_hash, hash, status, attempts)
            VALUES
                (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'PENDING', 0)
            "#,
            params![
                event.session_id,
                event.seq,
                event.id,
                event.event_type,
                source_str,
                severity_str,
                event.ts as i64,
                event.mono_ms as i64,
                payload_str,
                event.prev_hash,
                event.hash,
            ],
        )?;

        tx.execute(
            "UPDATE session SET last_seq = ?1, last_hash = ?2 WHERE id = ?3",
            params![event.seq as i64, event.hash, event.session_id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Fetch up to `limit` PENDING events for a session, ordered by seq ascending.
pub fn fetch_pending(conn: &Connection, session_id: &str, limit: usize) -> AppResult<Vec<Event>> {
    let mut stmt = conn.prepare(
        r#"
        SELECT id, seq, type, source, severity, ts, mono_ms, payload, prev_hash, hash
        FROM event_outbox
        WHERE session_id = ?1 AND status = 'PENDING'
        ORDER BY seq ASC
        LIMIT ?2
        "#,
    )?;

    let events = stmt.query_map(params![session_id, limit as i64], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, i64>(5)?,
            row.get::<_, i64>(6)?,
            row.get::<_, String>(7)?,
            row.get::<_, String>(8)?,
            row.get::<_, String>(9)?,
        ))
    })?;

    let mut result = Vec::new();
    for row in events {
        let (id, seq, event_type, source_str, severity_str, ts, mono_ms, payload_str, prev_hash, hash) = row?;

        let source = serde_json::from_str(&format!("\"{}\"", source_str))
            .unwrap_or(crate::events::model::EventSource::App);
        let severity = serde_json::from_str(&format!("\"{}\"", severity_str))
            .unwrap_or(crate::events::model::Severity::Info);
        let payload: serde_json::Value = serde_json::from_str(&payload_str)
            .unwrap_or(serde_json::Value::Object(Default::default()));

        result.push(Event {
            id,
            session_id: session_id.into(),
            seq: seq as u64,
            event_type,
            source,
            severity,
            ts: ts as u64,
            mono_ms: mono_ms as u64,
            payload,
            prev_hash,
            hash,
        });
    }

    Ok(result)
}

/// Mark all events with seq <= up_to_seq as SENT for a session.
pub fn mark_sent(conn: &Connection, session_id: &str, up_to_seq: u64) -> AppResult<u64> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;

    let count = conn.execute(
        r#"
        UPDATE event_outbox
        SET status = 'SENT', sent_at = ?1
        WHERE session_id = ?2 AND seq <= ?3 AND status = 'PENDING'
        "#,
        params![now_ms, session_id, up_to_seq as i64],
    )?;

    Ok(count as u64)
}

/// Count pending events for a session.
pub fn count_pending(conn: &Connection, session_id: &str) -> AppResult<u64> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM event_outbox WHERE session_id = ?1 AND status = 'PENDING'",
        params![session_id],
        |row| row.get(0),
    )?;
    Ok(count as u64)
}

/// Count all pending events across all sessions (for Recovery screen).
pub fn count_all_pending(conn: &Connection) -> AppResult<u64> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM event_outbox WHERE status = 'PENDING'",
        [],
        |row| row.get(0),
    )?;
    Ok(count as u64)
}

/// Fetch recent event summaries for debug list events (Dev Mode)
pub fn list_recent_summaries(
    conn: &Connection,
    session_id: &str,
    limit: usize,
) -> AppResult<Vec<crate::events::model::EventSummary>> {
    let mut stmt = conn.prepare(
        r#"
        SELECT seq, type, severity, ts
        FROM event_outbox
        WHERE session_id = ?1
        ORDER BY seq DESC
        LIMIT ?2
        "#,
    )?;

    let rows = stmt.query_map(params![session_id, limit as i64], |row| {
        let seq: i64 = row.get(0)?;
        let event_type: String = row.get(1)?;
        let severity_str: String = row.get(2)?;
        let ts: i64 = row.get(3)?;

        let severity = serde_json::from_str(&format!("\"{}\"", severity_str))
            .unwrap_or(crate::events::model::Severity::Info);

        Ok(crate::events::model::EventSummary {
            seq: seq as u64,
            event_type,
            severity,
            ts: ts as u64,
        })
    })?;

    let mut result = Vec::new();
    for r in rows {
        result.push(r?);
    }
    Ok(result)
}
