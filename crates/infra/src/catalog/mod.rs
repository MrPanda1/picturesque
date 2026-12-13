//! SQLite implementation of the catalog ports (ADR-0004).

mod analysis;
mod journal;
mod migrations;
mod photos;
mod pipeline;
mod query;
mod series;
mod settings;
mod stats;

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use picturesque_app::ports::catalog::CatalogError;
use rusqlite::Connection;

pub use migrations::LATEST_VERSION as SCHEMA_VERSION;

/// The catalog database. One connection behind a mutex: the catalog is a
/// local, single-user store and writes are short.
#[derive(Debug)]
pub struct SqliteCatalog {
    conn: Mutex<Connection>,
}

impl SqliteCatalog {
    /// Opens (creating if needed) the catalog at `path` and migrates it.
    pub fn open(path: &Path) -> Result<Self, CatalogError> {
        let conn =
            Connection::open(path).map_err(|e| storage(format!("open {}: {e}", path.display())))?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(storage)?;
        // A committed write survives a power loss: files are moved on the
        // strength of it.
        conn.pragma_update(None, "synchronous", "FULL")
            .map_err(storage)?;
        Self::init(conn)
    }

    /// An empty in-memory catalog, for tests.
    pub fn open_in_memory() -> Result<Self, CatalogError> {
        Self::init(Connection::open_in_memory().map_err(storage)?)
    }

    fn init(mut conn: Connection) -> Result<Self, CatalogError> {
        conn.pragma_update(None, "foreign_keys", true)
            .map_err(storage)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(storage)?;
        migrations::migrate(&mut conn).map_err(CatalogError::Storage)?;
        // The photo id mark (migration 0022) is a single row; should it go
        // missing, it is put back from the highest id.
        conn.execute(
            "INSERT OR IGNORE INTO photo_id_mark (one, last_id)
             SELECT 1, coalesce(max(id), 0) FROM photo",
            [],
        )
        .map_err(storage)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves SQLite itself consistent
        // (transactions roll back on drop), so the poison flag is ignored.
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Current schema version (`PRAGMA user_version`).
    pub fn schema_version(&self) -> Result<i64, CatalogError> {
        self.conn()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(storage)
    }
}

fn storage(e: impl std::fmt::Display) -> CatalogError {
    let message = e.to_string();
    // SQLITE_FULL's message; also what rusqlite shows for it.
    if message.contains("database or disk is full") {
        CatalogError::Full
    } else {
        CatalogError::Storage(message)
    }
}
