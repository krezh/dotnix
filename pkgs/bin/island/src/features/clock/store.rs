//! What the panel changes, kept in island's encrypted database: calendars added there with their
//! links, colors and whether each shows, the reminder, and each feed as last fetched, so events
//! show before the network is up.

use std::collections::HashMap;

use rusqlite::{OptionalExtension, params};

use crate::{db, time};

const MIGRATIONS: &[&str] = &["
    CREATE TABLE calendar_added (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        color TEXT NOT NULL,
        url TEXT NOT NULL,
        added INTEGER NOT NULL
    );
    CREATE TABLE calendar_choice (
        calendar TEXT PRIMARY KEY,
        color TEXT,
        shown INTEGER
    );
    CREATE TABLE calendar_pref (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    CREATE TABLE calendar_feed (
        calendar TEXT PRIMARY KEY,
        body TEXT NOT NULL,
        etag TEXT,
        modified TEXT,
        synced INTEGER NOT NULL
    );
"];

static DB: db::Owner = db::Owner::new("calendar", MIGRATIONS);

pub const REMINDER: &str = "reminder_minutes";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Added {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub color: Option<String>,
    pub shown: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cached {
    pub body: String,
    pub etag: Option<String>,
    pub modified: Option<String>,
    /// Seconds since the epoch.
    pub synced: i64,
}

pub fn added() -> Result<Vec<Added>, String> {
    DB.with("read the calendars", |db| {
        let mut statement =
            db.prepare("SELECT id, name, color, url FROM calendar_added ORDER BY added, id")?;
        let rows = statement.query_map([], |row| {
            Ok(Added {
                id: row.get(0)?,
                name: row.get(1)?,
                color: row.get(2)?,
                url: row.get(3)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    })
}

pub fn add(name: &str, color: &str, url: &str) -> Result<i64, String> {
    DB.with("add the calendar", |db| {
        db.execute(
            "INSERT INTO calendar_added (name, color, url, added) VALUES (?1, ?2, ?3, ?4)",
            params![name, color, url, time::now()],
        )?;
        Ok::<_, rusqlite::Error>(db.last_insert_rowid())
    })
}

pub fn remove(id: i64, key: &str) -> Result<(), String> {
    DB.with("remove the calendar", |db| {
        db.execute("DELETE FROM calendar_added WHERE id = ?1", params![id])?;
        db.execute(
            "DELETE FROM calendar_choice WHERE calendar = ?1",
            params![key],
        )?;
        db.execute(
            "DELETE FROM calendar_feed WHERE calendar = ?1",
            params![key],
        )
    })
    .map(drop)
}

pub fn set_added_color(id: i64, color: &str) -> Result<(), String> {
    DB.with("change the calendar's color", |db| {
        db.execute(
            "UPDATE calendar_added SET color = ?2 WHERE id = ?1",
            params![id, color],
        )
    })
    .map(drop)
}

pub fn choices() -> Result<HashMap<String, Choice>, String> {
    DB.with("read the calendar choices", |db| {
        let mut statement = db.prepare("SELECT calendar, color, shown FROM calendar_choice")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                Choice {
                    color: row.get(1)?,
                    shown: row.get::<_, Option<i64>>(2)?.map(|shown| shown != 0),
                },
            ))
        })?;
        rows.collect::<rusqlite::Result<HashMap<_, _>>>()
    })
}

pub fn set_color(key: &str, color: &str) -> Result<(), String> {
    DB.with("change the calendar's color", |db| {
        db.execute(
            "INSERT INTO calendar_choice (calendar, color) VALUES (?1, ?2)
             ON CONFLICT (calendar) DO UPDATE SET color = excluded.color",
            params![key, color],
        )
    })
    .map(drop)
}

pub fn set_shown(key: &str, shown: bool) -> Result<(), String> {
    DB.with("show or hide the calendar", |db| {
        db.execute(
            "INSERT INTO calendar_choice (calendar, shown) VALUES (?1, ?2)
             ON CONFLICT (calendar) DO UPDATE SET shown = excluded.shown",
            params![key, i64::from(shown)],
        )
    })
    .map(drop)
}

pub fn pref(key: &str) -> Result<Option<String>, String> {
    DB.with("read the calendar settings", |db| {
        db.query_row(
            "SELECT value FROM calendar_pref WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
    })
}

pub fn set_pref(key: &str, value: &str) -> Result<(), String> {
    DB.with("save the calendar settings", |db| {
        db.execute(
            "INSERT INTO calendar_pref (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
    })
    .map(drop)
}

pub fn cached(key: &str) -> Result<Option<Cached>, String> {
    DB.with("read the saved feed", |db| {
        db.query_row(
            "SELECT body, etag, modified, synced FROM calendar_feed WHERE calendar = ?1",
            params![key],
            |row| {
                Ok(Cached {
                    body: row.get(0)?,
                    etag: row.get(1)?,
                    modified: row.get(2)?,
                    synced: row.get(3)?,
                })
            },
        )
        .optional()
    })
}

pub fn save(key: &str, cached: &Cached) -> Result<(), String> {
    DB.with("save the feed", |db| {
        db.execute(
            "INSERT INTO calendar_feed (calendar, body, etag, modified, synced)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (calendar) DO UPDATE SET body = excluded.body, etag = excluded.etag,
                 modified = excluded.modified, synced = excluded.synced",
            params![
                key,
                cached.body,
                cached.etag,
                cached.modified,
                cached.synced
            ],
        )
    })
    .map(drop)
}

/// Fetched again and found unchanged.
pub fn touch(key: &str, synced: i64) -> Result<(), String> {
    DB.with("save the feed", |db| {
        db.execute(
            "UPDATE calendar_feed SET synced = ?2 WHERE calendar = ?1",
            params![key, synced],
        )
    })
    .map(drop)
}

/// Saved feeds of calendars no longer in the config go, so their events do not stay on disk.
pub fn keep_feeds(keys: &[String]) -> Result<(), String> {
    DB.with("tidy the saved feeds", |db| {
        let mut statement = db.prepare("SELECT calendar FROM calendar_feed")?;
        let stored = statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for key in stored.iter().filter(|key| !keys.contains(key)) {
            db.execute(
                "DELETE FROM calendar_feed WHERE calendar = ?1",
                params![key],
            )?;
        }
        Ok::<_, rusqlite::Error>(())
    })
}

#[cfg(test)]
#[path = "store_test.rs"]
mod tests;
