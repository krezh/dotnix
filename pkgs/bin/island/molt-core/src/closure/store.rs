use std::path::Path;

use rusqlite::{Connection, OpenFlags, Transaction};

const NIX_DATABASE: &str = "file:/nix/var/nix/db/db.sqlite";

#[derive(Debug, PartialEq, Eq)]
pub struct StorePath {
    pub path: String,
    pub nar_size: i64,
}

pub fn query_closures(old: &Path, new: &Path) -> Result<(Vec<StorePath>, Vec<StorePath>), String> {
    query_database(Path::new(NIX_DATABASE), old, new)
}

fn query_database(
    database: &Path,
    old: &Path,
    new: &Path,
) -> Result<(Vec<StorePath>, Vec<StorePath>), String> {
    let canonicalize = |root: &Path| {
        root.canonicalize()
            .map_err(|error| format!("cannot resolve closure root {}: {error}", root.display()))
    };
    let old = canonicalize(old)?;
    let new = canonicalize(new)?;
    let mut connection = open_database(database)
        .map_err(|error| format!("cannot open Nix store database: {error}"))?;
    let transaction = connection
        .transaction()
        .map_err(|error| format!("cannot start closure snapshot: {error}"))?;
    let old = query_closure(&transaction, &old)?;
    let new = query_closure(&transaction, &new)?;
    Ok((old, new))
}

fn open_database(database: &Path) -> rusqlite::Result<Connection> {
    let connection = Connection::open_with_flags(
        database,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_URI,
    )?;
    connection
        .execute_batch("PRAGMA mmap_size=268435456; PRAGMA temp_store=2; PRAGMA query_only=ON;")?;
    Ok(connection)
}

fn query_closure(transaction: &Transaction<'_>, root: &Path) -> Result<Vec<StorePath>, String> {
    let root = root
        .to_str()
        .ok_or_else(|| format!("closure root is not UTF-8: {}", root.display()))?;
    let query = || -> rusqlite::Result<Vec<StorePath>> {
        let mut statement = transaction.prepare(
            "WITH RECURSIVE graph(p) AS (
                 SELECT id FROM ValidPaths WHERE path = ?1
                 UNION
                 SELECT reference FROM Refs JOIN graph ON referrer = p
             )
             SELECT path, narSize FROM graph JOIN ValidPaths ON p = id ORDER BY path",
        )?;
        let rows = statement.query_map([root], |row| {
            Ok(StorePath {
                path: row.get(0)?,
                nar_size: row.get(1)?,
            })
        })?;
        rows.collect()
    };
    let paths = query().map_err(|error| format!("cannot read closure for {root}: {error}"))?;
    if paths.is_empty() {
        return Err(format!(
            "closure root is not registered in the Nix store: {root}"
        ));
    }
    Ok(paths)
}

#[cfg(test)]
#[path = "store_test.rs"]
mod tests;
