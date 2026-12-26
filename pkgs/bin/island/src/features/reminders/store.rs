use rusqlite::{Connection, Row, params};

use super::state::Reminder;
use crate::db;

const MIGRATIONS: &[&str] = &["
    CREATE TABLE IF NOT EXISTS reminders (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        due_ms INTEGER NOT NULL,
        message TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS reminders_due ON reminders (due_ms);
"];

pub(super) static DB: db::Owner = db::Owner::new("reminders", MIGRATIONS);

pub(super) fn add(db: &Connection, due_ms: i64, message: String) -> rusqlite::Result<Reminder> {
    db.execute(
        "INSERT INTO reminders (due_ms, message) VALUES (?1, ?2)",
        params![due_ms, message],
    )?;
    Ok(Reminder {
        id: db.last_insert_rowid(),
        due_ms,
        message,
    })
}

pub(super) fn remove(db: &Connection, id: i64) -> rusqlite::Result<bool> {
    db.execute("DELETE FROM reminders WHERE id = ?1", [id])
        .map(|rows| rows != 0)
}

fn read(row: &Row<'_>) -> rusqlite::Result<Reminder> {
    Ok(Reminder {
        id: row.get(0)?,
        due_ms: row.get(1)?,
        message: row.get(2)?,
    })
}

const ORDERED: &str = "SELECT id, due_ms, message FROM reminders ORDER BY due_ms, id";

pub(super) fn list(db: &Connection) -> rusqlite::Result<Vec<Reminder>> {
    db.prepare(ORDERED)?.query_map([], read)?.collect()
}

/// Visits due reminders in order and returns the first deadline still ahead.
pub(super) fn due(
    db: &Connection,
    now: i64,
    mut visit: impl FnMut(Reminder),
) -> rusqlite::Result<Option<i64>> {
    let mut statement = db.prepare(ORDERED)?;
    for row in statement.query_map([], read)? {
        let reminder = row?;
        if reminder.due_ms > now {
            return Ok(Some(reminder.due_ms));
        }
        visit(reminder);
    }
    Ok(None)
}

#[cfg(test)]
#[path = "store_test.rs"]
mod tests;
