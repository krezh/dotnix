//! SQLite persistence for tracked upstream pull requests.

use std::fs;
use std::path::PathBuf;

use rusqlite::{Connection, params};

use super::{ChannelStep, PrState, WatchedPr};

pub fn db_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
        })?;
    Some(base.join("molt").join("watchlist.db"))
}

pub fn open_db() -> rusqlite::Result<Option<Connection>> {
    let Some(path) = db_path() else {
        return Ok(None);
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let conn = Connection::open(path)?;
    init_db(&conn)?;
    Ok(Some(conn))
}

pub fn init_db(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS watched_prs (
            id             INTEGER PRIMARY KEY AUTOINCREMENT,
            owner          TEXT NOT NULL,
            repo           TEXT NOT NULL,
            pr_number      INTEGER NOT NULL,
            title          TEXT NOT NULL,
            html_url       TEXT NOT NULL,
            pr_state       TEXT NOT NULL,
            merge_commit   TEXT,
            merged_at      TEXT,
            channels_json  TEXT NOT NULL,
            added_at       INTEGER NOT NULL,
            last_checked   INTEGER NOT NULL,
            UNIQUE(owner, repo, pr_number)
        );",
    )
}

pub fn list_prs(conn: &Connection) -> rusqlite::Result<Vec<WatchedPr>> {
    let mut stmt = conn.prepare(
        "SELECT id, owner, repo, pr_number, title, html_url, pr_state, merge_commit, merged_at, channels_json, added_at, last_checked
         FROM watched_prs
         ORDER BY id DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        let pr_state_str: String = row.get(6)?;
        let pr_state = match pr_state_str.as_str() {
            "merged" => PrState::Merged,
            "closed" => PrState::Closed,
            _ => PrState::Open,
        };
        let channels_json: String = row.get(9)?;
        let channels: Vec<ChannelStep> = serde_json::from_str(&channels_json).unwrap_or_default();
        Ok(WatchedPr {
            id: row.get(0)?,
            owner: row.get(1)?,
            repo: row.get(2)?,
            pr_number: row.get::<_, i64>(3)? as u64,
            title: row.get(4)?,
            html_url: row.get(5)?,
            pr_state,
            merge_commit: row.get(7)?,
            merged_at: row.get(8)?,
            channels,
            added_at: row.get(10)?,
            last_checked: row.get(11)?,
        })
    })?;

    let mut result = Vec::new();
    for row in rows {
        result.push(row?);
    }
    Ok(result)
}

fn written(state: &PrState) -> &'static str {
    match state {
        PrState::Open => "open",
        PrState::Merged => "merged",
        PrState::Closed => "closed",
    }
}

pub fn update_pr(conn: &Connection, id: i64, pr: &WatchedPr) -> rusqlite::Result<()> {
    let channels_json = serde_json::to_string(&pr.channels).unwrap_or_else(|_| "[]".to_owned());
    conn.execute(
        "UPDATE watched_prs SET title = ?2, html_url = ?3, pr_state = ?4, merge_commit = ?5,
            merged_at = ?6, channels_json = ?7, last_checked = ?8
         WHERE id = ?1",
        params![
            id,
            pr.title,
            pr.html_url,
            written(&pr.pr_state),
            pr.merge_commit,
            pr.merged_at,
            channels_json,
            pr.last_checked,
        ],
    )
    .map(drop)
}

pub fn save_pr(conn: &Connection, pr: &WatchedPr) -> rusqlite::Result<i64> {
    let pr_state_str = written(&pr.pr_state);
    let channels_json = serde_json::to_string(&pr.channels).unwrap_or_else(|_| "[]".to_owned());
    conn.query_row(
        "INSERT INTO watched_prs (owner, repo, pr_number, title, html_url, pr_state, merge_commit, merged_at, channels_json, added_at, last_checked)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(owner, repo, pr_number) DO UPDATE SET
            title = excluded.title,
            html_url = excluded.html_url,
            pr_state = excluded.pr_state,
            merge_commit = excluded.merge_commit,
            merged_at = excluded.merged_at,
            channels_json = excluded.channels_json,
            last_checked = excluded.last_checked
         RETURNING id",
        params![
            pr.owner,
            pr.repo,
            pr.pr_number as i64,
            pr.title,
            pr.html_url,
            pr_state_str,
            pr.merge_commit,
            pr.merged_at,
            channels_json,
            pr.added_at,
            pr.last_checked,
        ],
        |row| row.get(0),
    )
}

pub fn delete_pr(conn: &Connection, id: i64) -> rusqlite::Result<bool> {
    let count = conn.execute("DELETE FROM watched_prs WHERE id = ?1", params![id])?;
    Ok(count > 0)
}

pub fn summary(conn: &Connection) -> rusqlite::Result<WatchlistSummary> {
    let prs = list_prs(conn)?;
    let total = prs.len();
    let ready_in_unstable = prs.iter().filter(|pr| pr.is_ready()).count();
    Ok(WatchlistSummary {
        total,
        ready_in_unstable,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WatchlistSummary {
    pub total: usize,
    pub ready_in_unstable: usize,
}

#[cfg(test)]
#[path = "db_test.rs"]
mod tests;
