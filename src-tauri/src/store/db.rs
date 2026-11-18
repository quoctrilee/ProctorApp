use rusqlite::{Connection, OpenFlags};
use std::path::Path;

use crate::error::{AppError, AppResult};
use super::migrations::run_migrations;

/// Open (or create) the SQLite database with correct PRAGMAs.
pub fn open_db(path: &Path) -> AppResult<Connection> {
    let mut conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
    )
    .map_err(|e| AppError::Database(format!("Cannot open DB: {}", e)))?;

    // Apply PRAGMAs
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;
         PRAGMA foreign_keys=ON;
         PRAGMA busy_timeout=5000;",
    )
    .map_err(|e| AppError::Database(format!("PRAGMA failed: {}", e)))?;

    // Quick integrity check
    let check: String = conn
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(|e| AppError::Database(format!("Integrity check failed: {}", e)))?;

    if check != "ok" {
        return Err(AppError::Database(format!(
            "Database integrity check failed: {}",
            check
        )));
    }

    // Run migrations
    run_migrations(&mut conn)?;

    Ok(conn)
}

/// Open DB, handling corruption: rename corrupt file and create fresh DB.
pub fn open_db_with_recovery(path: &Path) -> AppResult<(Connection, bool)> {
    match open_db(path) {
        Ok(conn) => Ok((conn, false)),
        Err(e) => {
            tracing::error!("DB open/integrity failed: {}. Renaming corrupt file.", e);

            // Rename corrupt file
            if path.exists() {
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                let corrupt_path = path.with_file_name(format!(
                    "{}.corrupt-{}",
                    path.file_name().unwrap_or_default().to_string_lossy(),
                    ts
                ));
                let _ = std::fs::rename(path, &corrupt_path);
                tracing::warn!("Renamed corrupt DB to {:?}", corrupt_path);
            }

            // Create fresh DB
            let conn = open_db(path)?;
            Ok((conn, true)) // second bool = was_corrupted
        }
    }
}

/// Cleanup: delete FINISHED sessions with finish_synced=1 older than 7 days.
pub fn cleanup_old_sessions(conn: &Connection) -> AppResult<u64> {
    let cutoff_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
        - 7 * 24 * 60 * 60 * 1000; // 7 days in ms

    let count = conn.execute(
        "DELETE FROM session WHERE state = 'FINISHED' AND finish_synced = 1 AND ended_at < ?1",
        rusqlite::params![cutoff_ms],
    )?;

    Ok(count as u64)
}
