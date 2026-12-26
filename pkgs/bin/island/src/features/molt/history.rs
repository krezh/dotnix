//! Every finished build's report, kept so an old build's changes can be looked at again: the
//! newest `KEEP` of each target, a rebuild of the same output replacing its earlier report. Failed
//! builds are kept apart, the newest `KEEP_FAILED` of each target, so they never push those out.

use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use molt_core::{
    build::{Target, failure::Failure},
    protocol::ActivationMode,
    report::Report,
};
use rusqlite::{Connection, params};
use tracing::warn;

use crate::{db, time};

pub(super) const KEEP: i64 = 50;
const KEEP_FAILED: i64 = 20;

/// Only ever append.
const MIGRATIONS: &[&str] = &[
    "
CREATE TABLE builds (
    id INTEGER PRIMARY KEY,
    target TEXT NOT NULL,
    output TEXT NOT NULL,
    built_at INTEGER NOT NULL,
    report TEXT NOT NULL,
    UNIQUE (target, output)
);
CREATE INDEX builds_by_target ON builds (target, built_at);
",
    "ALTER TABLE builds ADD COLUMN fate TEXT;",
    "
CREATE TABLE failures (
    id INTEGER PRIMARY KEY,
    target TEXT NOT NULL,
    failed_at INTEGER NOT NULL,
    failure TEXT NOT NULL
);
CREATE INDEX failures_by_target ON failures (target, failed_at);
",
];

static DB: db::Owner = db::Owner::new("molt", MIGRATIONS);

const fn target_key(target: Target) -> &'static str {
    match target {
        Target::NixOs => "nixos",
        Target::HomeManager => "home-manager",
    }
}

/// What became of a build after its review.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// Never activated.
    Left,
    Switched,
    /// Made the default for the next boot.
    Boot,
}

impl Fate {
    const fn key(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Switched => "switched",
            Self::Boot => "boot",
        }
    }

    fn read(key: &str) -> Option<Self> {
        [Self::Left, Self::Switched, Self::Boot]
            .into_iter()
            .find(|fate| fate.key() == key)
    }
}

impl From<ActivationMode> for Fate {
    fn from(mode: ActivationMode) -> Self {
        match mode {
            ActivationMode::Switch => Self::Switched,
            ActivationMode::Boot => Self::Boot,
        }
    }
}

/// A rebuild of an output that was activated keeps its fate.
fn write(db: &Connection, report: &Report, built_at: i64, keep: i64) -> Result<(), String> {
    let json = serde_json::to_string(report).map_err(|error| error.to_string())?;
    let target = target_key(report.target);
    let output = report.output.to_string_lossy();
    db.execute(
        "INSERT INTO builds (target, output, built_at, report, fate) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (target, output) DO UPDATE
         SET built_at = excluded.built_at, report = excluded.report,
             fate = COALESCE(builds.fate, excluded.fate)",
        params![target, output, built_at, json, Fate::Left.key()],
    )
    .map_err(|error| error.to_string())?;
    db.execute(
        "DELETE FROM builds WHERE target = ?1 AND id NOT IN
         (SELECT id FROM builds WHERE target = ?1 ORDER BY built_at DESC, id DESC LIMIT ?2)",
        params![target, keep],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

/// Saves the build too when it is not there yet, as its save may still wait on the keyring.
fn write_fate(db: &Connection, report: &Report, fate: Fate, now: i64) -> Result<(), String> {
    let json = serde_json::to_string(report).map_err(|error| error.to_string())?;
    let target = target_key(report.target);
    let output = report.output.to_string_lossy();
    db.execute(
        "INSERT INTO builds (target, output, built_at, report, fate) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (target, output) DO UPDATE SET fate = excluded.fate",
        params![target, output, now, json, fate.key()],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

/// Call it off the UI thread, as it may wait on the keyring.
pub(super) fn activated(report: &Report, mode: ActivationMode) {
    if let Err(error) = DB.with("save what became of a build to molt's history", |db| {
        write_fate(db, report, mode.into(), time::now())
    }) {
        warn!("{error}");
    }
}

fn write_failure(db: &Connection, failure: &Failure, now: i64, keep: i64) -> Result<(), String> {
    let json = serde_json::to_string(failure).map_err(|error| error.to_string())?;
    let target = target_key(failure.target);
    db.execute(
        "INSERT INTO failures (target, failed_at, failure) VALUES (?1, ?2, ?3)",
        params![target, now, json],
    )
    .map_err(|error| error.to_string())?;
    db.execute(
        "DELETE FROM failures WHERE target = ?1 AND id NOT IN
         (SELECT id FROM failures WHERE target = ?1 ORDER BY failed_at DESC, id DESC LIMIT ?2)",
        params![target, keep],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

/// Call it off the UI thread, as it may wait on the keyring.
pub(super) fn save_failure(failure: &Failure, failed_at: i64) {
    if let Err(error) = DB.with("save a failed build to molt's history", |db| {
        write_failure(db, failure, failed_at, KEEP_FAILED)
    }) {
        warn!("{error}");
    }
}

/// Call it off the UI thread, as it may wait on the keyring.
pub(super) fn save(report: &Report) {
    if let Err(error) = DB.with("save a build to molt's history", |db| {
        write(db, report, time::now(), KEEP)
    }) {
        warn!("{error}");
    }
}

/// A build read back from history.
#[derive(Clone)]
pub struct Saved {
    /// Unix seconds.
    pub built_at: i64,
    pub report: Report,
    /// `None` for one saved before this was kept.
    pub fate: Option<Fate>,
    /// Its output is still in the Nix store.
    pub in_store: bool,
    /// The generation it was compared with, while a profile link still points at it.
    pub generation: Option<u64>,
}

/// A build that failed, read back from history.
#[derive(Clone)]
pub struct Failed {
    /// Its row's.
    pub id: i64,
    /// Unix seconds.
    pub failed_at: i64,
    pub failure: Arc<Failure>,
}

#[derive(Clone)]
pub enum Entry {
    Built(Saved),
    Failed(Failed),
}

impl Entry {
    pub fn target(&self) -> Target {
        match self {
            Self::Built(saved) => saved.report.target,
            Self::Failed(failed) => failed.failure.target,
        }
    }

    /// When it was built or failed, in Unix seconds.
    pub const fn at(&self) -> i64 {
        match self {
            Self::Built(saved) => saved.built_at,
            Self::Failed(failed) => failed.failed_at,
        }
    }
}

/// Where the target's generation links are, and what their names start with.
fn profiles(target: Target) -> Option<(PathBuf, &'static str)> {
    match target {
        Target::NixOs => Some((PathBuf::from("/nix/var/nix/profiles"), "system-")),
        Target::HomeManager => {
            let home = || env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state"));
            let state = env::var_os("XDG_STATE_HOME")
                .map(PathBuf::from)
                .or_else(home)?;
            Some((state.join("nix/profiles"), "home-manager-"))
        }
    }
}

/// The newest `<prefix><n>-link` in `profiles` that points at `closure`.
fn generation(profiles: &Path, prefix: &str, closure: &Path) -> Option<u64> {
    fs::read_dir(profiles)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name();
            let number = name
                .to_str()?
                .strip_prefix(prefix)?
                .strip_suffix("-link")?
                .parse::<u64>()
                .ok()?;
            (fs::canonicalize(entry.path()).ok()? == closure).then_some(number)
        })
        .max()
}

/// Why history could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    /// The keyring stayed locked.
    Locked,
    Failed(String),
}

/// Newest first; a report that no longer reads is left out.
fn list(db: &Connection) -> Result<Vec<(i64, Report, Option<Fate>)>, rusqlite::Error> {
    let mut statement =
        db.prepare("SELECT built_at, report, fate FROM builds ORDER BY built_at DESC, id DESC")?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
        ))
    })?;
    let mut saved = Vec::new();
    for row in rows {
        let (built_at, json, fate) = row?;
        match serde_json::from_str(&json) {
            Ok(report) => {
                saved.push((built_at, report, fate.as_deref().and_then(Fate::read)));
            }
            Err(error) => warn!("cannot read a saved build back: {error}"),
        }
    }
    Ok(saved)
}

/// Newest first; a failure that no longer reads is left out.
fn list_failures(db: &Connection) -> Result<Vec<Failed>, rusqlite::Error> {
    let mut statement =
        db.prepare("SELECT id, failed_at, failure FROM failures ORDER BY failed_at DESC, id DESC")?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    let mut failures = Vec::new();
    for row in rows {
        let (id, failed_at, json) = row?;
        match serde_json::from_str(&json) {
            Ok(failure) => failures.push(Failed {
                id,
                failed_at,
                failure: Arc::new(failure),
            }),
            Err(error) => warn!("cannot read a failed build back: {error}"),
        }
    }
    Ok(failures)
}

/// Finished and failed builds, newest first. Call it off the UI thread, as it may wait on the
/// keyring.
pub(super) fn read() -> Result<Vec<Entry>, Unread> {
    let both = |db: &Connection| Ok::<_, rusqlite::Error>((list(db)?, list_failures(db)?));
    let (saved, failures) = DB.with("read molt's history", both).map_err(|error| {
        if db::refused() {
            Unread::Locked
        } else {
            Unread::Failed(error)
        }
    })?;
    let mut entries: Vec<Entry> = saved
        .into_iter()
        .map(|(built_at, report, fate)| {
            Entry::Built(Saved {
                built_at,
                fate,
                in_store: report.output.exists(),
                generation: profiles(report.target)
                    .and_then(|(dir, prefix)| generation(&dir, prefix, &report.baseline)),
                report,
            })
        })
        .chain(failures.into_iter().map(Entry::Failed))
        .collect();
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.at()));
    Ok(entries)
}

#[cfg(test)]
#[path = "history_test.rs"]
mod tests;
