use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{
    error::{AppError, AppResult},
    session::state::SessionState,
};

/// Data returned to the UI about the current session
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct SessionSnapshot {
    pub session_id: String,
    pub code: String,
    pub state: String,
    pub exam: serde_json::Value,
    pub student: serde_json::Value,
    pub clock_offset_ms: i64,
    pub joined_at: i64,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    pub finish_reason: Option<String>,
    pub finish_synced: bool,
    pub last_seq: u64,
    pub warning_count: u64,
}

/// Info shown on the Recovery screen
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export, export_to = "../../src/bindings/")]
pub struct RecoveryInfo {
    pub session_id: String,
    pub exam_title: String,
    pub joined_at: i64,
    pub state: String,
    pub unsynced_events: u64,
}

/// Full session row for internal use
#[derive(Debug, Clone)]
pub struct SessionRow {
    pub id: String,
    pub code: String,
    pub token: String,
    pub server_base_url: String,
    pub ws_url: String,
    pub chain_seed: String,
    pub exam_json: String,
    pub student_json: String,
    pub policy_json: String,
    pub state: String,
    pub clock_offset_ms: i64,
    pub joined_at: i64,
    pub started_at: Option<i64>,
    pub ended_at: Option<i64>,
    pub finish_reason: Option<String>,
    pub finish_synced: bool,
    pub last_seq: u64,
    pub last_hash: String,
}

pub fn insert_session(conn: &Connection, row: &SessionRow) -> AppResult<()> {
    conn.execute(
        r#"
        INSERT INTO session
            (id, code, token, server_base_url, ws_url, chain_seed,
             exam_json, student_json, policy_json, state,
             clock_offset_ms, joined_at, last_seq, last_hash)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
        "#,
        params![
            row.id,
            row.code,
            row.token,
            row.server_base_url,
            row.ws_url,
            row.chain_seed,
            row.exam_json,
            row.student_json,
            row.policy_json,
            row.state,
            row.clock_offset_ms,
            row.joined_at,
            row.last_seq,
            row.last_hash,
        ],
    )?;
    Ok(())
}

pub fn update_session_state(
    conn: &Connection,
    session_id: &str,
    state: SessionState,
) -> AppResult<()> {
    conn.execute(
        "UPDATE session SET state = ?1 WHERE id = ?2",
        params![state.as_db_str(), session_id],
    )?;
    Ok(())
}

pub fn update_session_started(conn: &Connection, session_id: &str, started_at: i64) -> AppResult<()> {
    conn.execute(
        "UPDATE session SET state = 'IN_PROGRESS', started_at = COALESCE(started_at, ?1) WHERE id = ?2",
        params![started_at, session_id],
    )?;
    Ok(())
}

pub fn update_session_ended(
    conn: &Connection,
    session_id: &str,
    ended_at: i64,
    reason: &str,
) -> AppResult<()> {
    conn.execute(
        "UPDATE session SET state = 'FINISHING', ended_at = ?1, finish_reason = ?2 WHERE id = ?3",
        params![ended_at, reason, session_id],
    )?;
    Ok(())
}

pub fn update_session_finished(conn: &Connection, session_id: &str, synced: bool) -> AppResult<()> {
    conn.execute(
        "UPDATE session SET state = 'FINISHED', finish_synced = ?1 WHERE id = ?2",
        params![synced as i32, session_id],
    )?;
    Ok(())
}

pub fn update_clock_offset(conn: &Connection, session_id: &str, offset_ms: i64) -> AppResult<()> {
    conn.execute(
        "UPDATE session SET clock_offset_ms = ?1 WHERE id = ?2",
        params![offset_ms, session_id],
    )?;
    Ok(())
}

pub fn get_active_session(conn: &Connection) -> AppResult<Option<SessionRow>> {
    let mut stmt = conn.prepare(
        r#"
        SELECT id, code, token, server_base_url, ws_url, chain_seed,
               exam_json, student_json, policy_json, state,
               clock_offset_ms, joined_at, started_at, ended_at,
               finish_reason, finish_synced, last_seq, last_hash
        FROM session
        WHERE state NOT IN ('FINISHED')
        ORDER BY joined_at DESC
        LIMIT 1
        "#,
    )?;

    let row = stmt.query_row([], |row| {
        Ok(SessionRow {
            id: row.get(0)?,
            code: row.get(1)?,
            token: row.get(2)?,
            server_base_url: row.get(3)?,
            ws_url: row.get(4)?,
            chain_seed: row.get(5)?,
            exam_json: row.get(6)?,
            student_json: row.get(7)?,
            policy_json: row.get(8)?,
            state: row.get(9)?,
            clock_offset_ms: row.get(10)?,
            joined_at: row.get(11)?,
            started_at: row.get(12)?,
            ended_at: row.get(13)?,
            finish_reason: row.get(14)?,
            finish_synced: row.get::<_, i32>(15)? != 0,
            last_seq: row.get::<_, i64>(16)? as u64,
            last_hash: row.get(17)?,
        })
    });

    match row {
        Ok(r) => Ok(Some(r)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(AppError::Database(e.to_string())),
    }
}

pub fn get_session_by_id(conn: &Connection, id: &str) -> AppResult<Option<SessionRow>> {
    let mut stmt = conn.prepare(
        r#"
        SELECT id, code, token, server_base_url, ws_url, chain_seed,
               exam_json, student_json, policy_json, state,
               clock_offset_ms, joined_at, started_at, ended_at,
               finish_reason, finish_synced, last_seq, last_hash
        FROM session WHERE id = ?1
        "#,
    )?;

    let row = stmt.query_row(params![id], |row| {
        Ok(SessionRow {
            id: row.get(0)?,
            code: row.get(1)?,
            token: row.get(2)?,
            server_base_url: row.get(3)?,
            ws_url: row.get(4)?,
            chain_seed: row.get(5)?,
            exam_json: row.get(6)?,
            student_json: row.get(7)?,
            policy_json: row.get(8)?,
            state: row.get(9)?,
            clock_offset_ms: row.get(10)?,
            joined_at: row.get(11)?,
            started_at: row.get(12)?,
            ended_at: row.get(13)?,
            finish_reason: row.get(14)?,
            finish_synced: row.get::<_, i32>(15)? != 0,
            last_seq: row.get::<_, i64>(16)? as u64,
            last_hash: row.get(17)?,
        })
    });

    match row {
        Ok(r) => Ok(Some(r)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(AppError::Database(e.to_string())),
    }
}

impl SessionRow {
    pub fn to_snapshot(&self) -> SessionSnapshot {
        let exam: serde_json::Value = serde_json::from_str(&self.exam_json).unwrap_or_default();
        let student: serde_json::Value =
            serde_json::from_str(&self.student_json).unwrap_or_default();
        SessionSnapshot {
            session_id: self.id.clone(),
            code: self.code.clone(),
            state: self.state.clone(),
            exam,
            student,
            clock_offset_ms: self.clock_offset_ms,
            joined_at: self.joined_at,
            started_at: self.started_at,
            ended_at: self.ended_at,
            finish_reason: self.finish_reason.clone(),
            finish_synced: self.finish_synced,
            last_seq: self.last_seq,
            warning_count: 0,
        }
    }
}
