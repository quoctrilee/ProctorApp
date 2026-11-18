use rusqlite::Connection;
use rusqlite_migration::{Migrations, M};

use crate::error::{AppError, AppResult};

/// Run all pending database migrations.
pub fn run_migrations(conn: &mut Connection) -> AppResult<()> {
    let migrations = Migrations::new(vec![
        M::up(include_str!("migrations/0001_init.sql")),
    ]);

    migrations
        .to_latest(conn)
        .map_err(|e| AppError::Database(format!("Migration failed: {}", e)))?;

    Ok(())
}
