//! What is remembered of each download while island is not running. Links can hold passwords, so
//! they are kept in island's encrypted database.

use std::{collections::BTreeMap, path::PathBuf};

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use tracing::warn;

use super::{
    files::{self, Left},
    queue::Entry,
    state::Stage,
};
use crate::db;

const MIGRATIONS: &[&str] =
    &["CREATE TABLE downloads (id INTEGER PRIMARY KEY, kept TEXT NOT NULL)"];

static DB: db::Owner = db::Owner::new("downloads", MIGRATIONS);

/// The oldest finished ones beyond this many are forgotten; their files stay.
const MOST_FINISHED: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Ended {
    Finished { at: i64 },
    Failed { code: i32, why: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    link: String,
    dir: PathBuf,
    path: Option<PathBuf>,
    left: Option<Left>,
    total: u64,
    done: u64,
    paused: bool,
    ended: Option<Ended>,
}

impl Kept {
    pub fn of(entry: &Entry) -> Self {
        let ended = match &entry.shown.stage {
            Stage::Finished { at, .. } => Some(Ended::Finished { at: *at }),
            Stage::Failed(why) => Some(Ended::Failed {
                code: entry.code,
                why: why.clone(),
            }),
            _ => None,
        };
        Self {
            link: entry.link.clone(),
            dir: entry.dir.clone(),
            path: entry.path.clone(),
            left: entry.left,
            total: entry.shown.total,
            // While it runs this changes all the time, and the engine keeps it itself.
            done: if entry.shown.is_running() {
                0
            } else {
                entry.shown.done
            },
            paused: entry.paused,
            ended,
        }
    }

    pub fn entry(self, id: u64) -> Entry {
        let mut entry = Entry::new(id, self.link, self.dir);
        if let Some(name) = self.path.as_deref().and_then(|path| path.file_name()) {
            entry.shown.name = files::shown(&name.to_string_lossy());
        }
        entry.path = self.path;
        entry.left = self.left;
        entry.shown.total = self.total;
        entry.shown.done = self.done;
        entry.paused = self.paused;
        entry.shown.stage = match self.ended {
            Some(Ended::Finished { at }) => Stage::Finished { at, gone: false },
            Some(Ended::Failed { code, why }) => {
                entry.code = code;
                Stage::Failed(why)
            }
            None if self.paused => Stage::Paused,
            None => Stage::Waiting,
        };
        entry
    }
}

/// Newest first.
fn load(db: &Connection) -> rusqlite::Result<Vec<Entry>> {
    let mut asked = db.prepare("SELECT id, kept FROM downloads ORDER BY id DESC")?;
    let rows = asked.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    let mut entries = Vec::new();
    for row in rows {
        let (id, kept): (i64, String) = row?;
        match (u64::try_from(id), serde_json::from_str::<Kept>(&kept)) {
            (Ok(id), Ok(kept)) => entries.push(kept.entry(id)),
            _ => warn!(id, "cannot read a remembered download"),
        }
    }
    Ok(entries)
}

fn save(
    db: &Connection,
    before: &BTreeMap<u64, Kept>,
    now: &BTreeMap<u64, Kept>,
) -> Result<(), Box<dyn std::error::Error>> {
    let change = db.unchecked_transaction()?;
    for id in before.keys().filter(|id| !now.contains_key(id)) {
        change.execute(
            "DELETE FROM downloads WHERE id = ?1",
            params![i64::try_from(*id)?],
        )?;
    }
    for (id, kept) in now {
        if before.get(id) != Some(kept) {
            change.execute(
                "INSERT INTO downloads (id, kept) VALUES (?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET kept = excluded.kept",
                params![i64::try_from(*id)?, serde_json::to_string(kept)?],
            )?;
        }
    }
    change.commit()?;
    Ok(())
}

/// Which finished ones are one too many.
pub fn surplus(entries: &[Entry]) -> Vec<u64> {
    entries
        .iter()
        .filter(|entry| entry.shown.is_finished())
        .skip(MOST_FINISHED)
        .map(|entry| entry.shown.id)
        .collect()
}

#[derive(Default)]
pub struct Store {
    /// As it was last written.
    written: BTreeMap<u64, Kept>,
}

impl Store {
    pub fn load(&mut self) -> Result<Vec<Entry>, String> {
        let entries = DB.with("read the remembered downloads", load)?;
        self.written.extend(
            entries
                .iter()
                .map(|entry| (entry.shown.id, Kept::of(entry))),
        );
        Ok(entries)
    }

    /// Writes only what changed since the last time.
    pub fn save(&mut self, entries: &[Entry]) -> Result<(), String> {
        let now: BTreeMap<u64, Kept> = entries
            .iter()
            .map(|entry| (entry.shown.id, Kept::of(entry)))
            .collect();
        if now != self.written {
            DB.with("remember the downloads", |db| save(db, &self.written, &now))?;
            self.written = now;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "store_test.rs"]
mod tests;
