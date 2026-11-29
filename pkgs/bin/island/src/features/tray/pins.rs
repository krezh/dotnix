//! Which tray apps stay in the bar rather than folding away, by their SNI Id, kept across restarts.

use rusqlite::{Connection, params};
use tracing::warn;

use crate::db;

/// Only ever append.
const MIGRATIONS: &[&str] = &["
CREATE TABLE pins (
    id TEXT PRIMARY KEY
);
"];

static DB: db::Owner = db::Owner::new("tray", MIGRATIONS);

fn read(db: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut statement = db.prepare("SELECT id FROM pins ORDER BY rowid")?;
    let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
    rows.collect()
}

fn write(db: &Connection, id: &str, pinned: bool) -> rusqlite::Result<usize> {
    if pinned {
        db.execute("INSERT OR IGNORE INTO pins (id) VALUES (?1)", params![id])
    } else {
        db.execute("DELETE FROM pins WHERE id = ?1", params![id])
    }
}

/// Call it off the UI thread, as it may wait on the keyring.
pub(super) fn load() -> Vec<String> {
    DB.with("read the tray's pins", read)
        .unwrap_or_else(|error| {
            warn!("{error}");
            Vec::new()
        })
}

pub(super) fn save(id: &str, pinned: bool) {
    if let Err(error) = DB.with("save a tray pin", |db| write(db, id, pinned)) {
        warn!("{error}");
    }
}

#[cfg(test)]
#[path = "pins_test.rs"]
mod tests;
