//! How much went over the network each day, kept in island's database so a week survives
//! restarts.

use rusqlite::{Connection, params};

use crate::db;

/// Only ever append.
const MIGRATIONS: &[&str] = &["
CREATE TABLE usage (
    day TEXT PRIMARY KEY,
    rx INTEGER NOT NULL,
    tx INTEGER NOT NULL
);
"];

static DB: db::Owner = db::Owner::new("network", MIGRATIONS);

pub const DAYS: i64 = 7;

/// Bytes as SQLite keeps them, which is signed, so no sum of two can overflow.
fn stored(bytes: u64) -> i64 {
    i64::try_from(bytes).unwrap_or(i64::MAX).min(i64::MAX / 2)
}

/// Adds to the day's totals.
pub fn add(day: &str, rx: u64, tx: u64) -> Result<(), String> {
    DB.with("save the data used", |db| {
        db.execute(
            "INSERT INTO usage (day, rx, tx) VALUES (?1, ?2, ?3)
             ON CONFLICT (day) DO UPDATE SET rx = min(rx + excluded.rx, ?4),
                tx = min(tx + excluded.tx, ?4)",
            params![day, stored(rx), stored(tx), i64::MAX / 2],
        )
        .map(drop)
    })
}

/// Received and sent on each day from `since` on, as `YYYY-MM-DD`.
pub fn read(since: &str) -> Result<Vec<(String, u64, u64)>, String> {
    DB.with("read the data used", |db| days(db, since))
}

fn days(db: &Connection, since: &str) -> rusqlite::Result<Vec<(String, u64, u64)>> {
    db.execute("DELETE FROM usage WHERE day < ?1", params![since])?;
    let mut statement = db.prepare("SELECT day, rx, tx FROM usage WHERE day >= ?1 ORDER BY day")?;
    let rows = statement.query_map(params![since], |row| {
        Ok((
            row.get::<_, String>(0)?,
            u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0),
            u64::try_from(row.get::<_, i64>(2)?).unwrap_or(0),
        ))
    })?;
    rows.collect()
}
