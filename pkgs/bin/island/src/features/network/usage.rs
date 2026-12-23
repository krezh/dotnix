//! How much went over the network each day, kept in island's database so a week survives
//! restarts.

use rusqlite::{Connection, OptionalExtension, params};

use crate::db;

/// Only ever append.
const MIGRATIONS: &[&str] = &[
    "
CREATE TABLE usage (
    day TEXT PRIMARY KEY,
    rx INTEGER NOT NULL,
    tx INTEGER NOT NULL
);
",
    "
CREATE TABLE counted (
    interface TEXT PRIMARY KEY,
    boot TEXT NOT NULL,
    rx INTEGER NOT NULL,
    tx INTEGER NOT NULL
);
",
];

static DB: db::Owner = db::Owner::new("network", MIGRATIONS);

pub const DAYS: i64 = 7;

/// Bytes as SQLite keeps them, which is signed, so no sum of two can overflow.
fn stored(bytes: u64) -> i64 {
    i64::try_from(bytes).unwrap_or(i64::MAX).min(i64::MAX / 2)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counted {
    pub interface: String,
    pub rx: u64,
    pub tx: u64,
}

/// Adds to the day what went over each interface since its counters were last kept, by this
/// island or one before it.
pub fn add(day: &str, boot: &str, counted: &[Counted]) -> Result<(), String> {
    DB.with("save the data used", |db| {
        let kept = db.unchecked_transaction()?;
        add_to(&kept, day, boot, counted)?;
        kept.commit()
    })
}

fn add_to(db: &Connection, day: &str, boot: &str, counted: &[Counted]) -> rusqlite::Result<()> {
    let first: bool = db.query_row("SELECT NOT EXISTS (SELECT 1 FROM counted)", [], |row| {
        row.get(0)
    })?;
    let (mut rx, mut tx) = (0_u64, 0_u64);
    for each in counted {
        let before = db
            .query_row(
                "SELECT rx, tx FROM counted WHERE interface = ?1 AND boot = ?2",
                params![each.interface, boot],
                |row| {
                    Ok((
                        u64::try_from(row.get::<_, i64>(0)?).unwrap_or(0),
                        u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0),
                    ))
                },
            )
            .optional()?;
        if before.is_some() || !first {
            let (rx_before, tx_before) = before.unwrap_or_default();
            rx = rx.saturating_add(moved(rx_before, each.rx));
            tx = tx.saturating_add(moved(tx_before, each.tx));
        }
        db.execute(
            "INSERT INTO counted (interface, boot, rx, tx) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (interface) DO UPDATE
             SET boot = excluded.boot, rx = excluded.rx, tx = excluded.tx",
            params![each.interface, boot, stored(each.rx), stored(each.tx)],
        )?;
    }
    if rx == 0 && tx == 0 {
        return Ok(());
    }
    db.execute(
        "INSERT INTO usage (day, rx, tx) VALUES (?1, ?2, ?3)
         ON CONFLICT (day) DO UPDATE SET rx = min(rx + excluded.rx, ?4),
            tx = min(tx + excluded.tx, ?4)",
        params![day, stored(rx), stored(tx), i64::MAX / 2],
    )
    .map(drop)
}

const fn moved(before: u64, now: u64) -> u64 {
    if now >= before { now - before } else { now }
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

#[cfg(test)]
#[path = "usage_test.rs"]
mod tests;
