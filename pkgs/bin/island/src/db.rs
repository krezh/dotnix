//! The `schema` table remembers how many of each owner's migrations have run, so owners change
//! their own tables without knowing of each other.

use std::{
    fmt::Display,
    fs,
    io::Read,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use rusqlite::{Connection, ErrorCode, OptionalExtension, params};
use tracing::{info, warn};

use crate::{keyring, lock::SecretBytes, paths, sync::lock, time};

const BUSY: Duration = Duration::from_secs(5);
const PLAIN_HEADER: &[u8; 16] = b"SQLite format 3\0";

static KEY: Mutex<Option<Arc<SecretBytes>>> = Mutex::new(None);
static REFUSED: AtomicBool = AtomicBool::new(false);
static OPENING: Mutex<()> = Mutex::new(());

pub struct Owner {
    name: &'static str,
    migrations: &'static [&'static str],
    shared: Mutex<Option<Connection>>,
}

impl Owner {
    /// Only ever append to `migrations`.
    pub const fn new(name: &'static str, migrations: &'static [&'static str]) -> Self {
        Self {
            name,
            migrations,
            shared: Mutex::new(None),
        }
    }

    /// Each migration that has not run before runs once, in its own transaction.
    pub fn open(&self) -> Result<Connection, String> {
        let state = paths::state().ok_or("no home directory")?;
        fs::create_dir_all(&state)
            .map_err(|error| format!("cannot create {}: {error}", state.display()))?;
        let key = key()?;
        open_at(
            &state.join("island.db"),
            key.as_bytes(),
            self.name,
            self.migrations,
        )
    }

    /// On the owner's shared connection, opened on first use and again after `work` fails.
    pub fn with<T, E: Display>(
        &self,
        doing: &str,
        work: impl FnOnce(&Connection) -> Result<T, E>,
    ) -> Result<T, String> {
        self.shared(|| self.open(), doing, work)
    }

    fn shared<T, E: Display>(
        &self,
        open: impl FnOnce() -> Result<Connection, String>,
        doing: &str,
        work: impl FnOnce(&Connection) -> Result<T, E>,
    ) -> Result<T, String> {
        let mut shared = lock(&self.shared);
        let db = match shared.take() {
            Some(db) => db,
            None => open()?,
        };
        let done = work(&db).map_err(|error| format!("cannot {doing}: {error}"))?;
        *shared = Some(db);
        Ok(done)
    }
}

#[cfg(test)]
pub fn memory(migrations: &[&str]) -> Connection {
    let db = Connection::open_in_memory().unwrap();
    for migration in migrations {
        db.execute_batch(migration).unwrap();
    }
    db
}

/// The keyring was asked to unlock and stayed locked, so the owners wait for it.
pub fn refused() -> bool {
    REFUSED.load(Ordering::Relaxed)
}

/// The next open asks the keyring to unlock again, as when the user asks for it.
pub fn ask_again() {
    REFUSED.store(false, Ordering::Relaxed);
}

/// Asks the keyring to unlock once. Once its prompt is dismissed or left unanswered, the owners'
/// retries only look whether it has been unlocked since, such as at the next login, so the prompt
/// does not come back again and again.
fn key() -> Result<Arc<SecretBytes>, String> {
    let mut cached = lock(&KEY);
    if let Some(key) = cached.as_ref() {
        return Ok(Arc::clone(key));
    }
    let ask = !REFUSED.load(Ordering::Relaxed);
    match keyring::database_key(ask) {
        Ok(key) => {
            REFUSED.store(false, Ordering::Relaxed);
            let key = Arc::new(key);
            *cached = Some(Arc::clone(&key));
            Ok(key)
        }
        Err(keyring::Failure::Refused(error)) => {
            if ask {
                warn!("{error}; island will not ask again until the keyring is unlocked");
            }
            REFUSED.store(true, Ordering::Relaxed);
            Err(error)
        }
        Err(keyring::Failure::Other(error)) => Err(error),
    }
}

#[derive(Debug)]
enum UnlockError {
    Sqlite(rusqlite::Error),
    Secret(String),
}

impl From<rusqlite::Error> for UnlockError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

fn pragma_key_sql(key: &[u8]) -> Result<SecretBytes, String> {
    const PREFIX: &[u8] = b"PRAGMA key = \"x'";
    const SUFFIX: &[u8] = b"'\";";
    const HEX: &[u8; 16] = b"0123456789abcdef";

    let hex_len = key
        .len()
        .checked_mul(2)
        .ok_or_else(|| "database key length overflow".to_owned())?;
    let total = PREFIX
        .len()
        .checked_add(hex_len)
        .and_then(|len| len.checked_add(SUFFIX.len()))
        .ok_or_else(|| "database key pragma overflow".to_owned())?;
    let mut buffer = SecretBytes::new(total)?;
    let out = buffer.as_mut_bytes();
    out[..PREFIX.len()].copy_from_slice(PREFIX);
    let mut pos = PREFIX.len();
    for &byte in key {
        out[pos] = HEX[(byte >> 4) as usize];
        out[pos + 1] = HEX[(byte & 0x0f) as usize];
        pos += 2;
    }
    out[pos..pos + SUFFIX.len()].copy_from_slice(SUFFIX);
    Ok(buffer)
}

fn unlock(path: &Path, key: &[u8]) -> Result<Connection, UnlockError> {
    let db = Connection::open(path)?;
    db.busy_timeout(BUSY)?;
    let pragma = pragma_key_sql(key).map_err(UnlockError::Secret)?;
    let sql = std::str::from_utf8(pragma.as_bytes())
        .map_err(|error| UnlockError::Secret(error.to_string()))?;
    let executed = db.execute_batch(sql);
    drop(pragma);
    executed?;
    db.query_row("SELECT count(*) FROM sqlite_master", [], |row| {
        row.get::<_, i64>(0)
    })?;
    Ok(db)
}

/// An unencrypted one from before encryption is deleted, so its history does not stay on disk in
/// the clear; one encrypted under a key the keyring no longer has is kept beside it.
fn set_aside(path: &Path) -> Result<(), String> {
    let mut header = [0_u8; 16];
    let plain = fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut header))
        .is_ok()
        && &header == PLAIN_HEADER;
    for suffix in ["-wal", "-shm"] {
        let _ = fs::remove_file(path.with_extension(format!("db{suffix}")));
    }
    if plain {
        fs::remove_file(path).map_err(|error| {
            format!("cannot remove the unencrypted {}: {error}", path.display())
        })?;
        info!(path = %path.display(), "removed the unencrypted database from before encryption");
    } else {
        let seconds = time::now();
        let aside = path.with_extension(format!("db.unreadable-{seconds}"));
        fs::rename(path, &aside)
            .map_err(|error| format!("cannot move {} aside: {error}", path.display()))?;
        warn!(kept = %aside.display(), "the keyring's key does not open the database; starting a new one");
    }
    Ok(())
}

fn open_at(
    path: &Path,
    key: &[u8],
    owner: &str,
    migrations: &[&str],
) -> Result<Connection, String> {
    let fail = |error: rusqlite::Error| format!("{}: {error}", path.display());
    // Switching to WAL and migrating both fail if workers race on a new database.
    let _opening = lock(&OPENING);
    let mut db = match unlock(path, key) {
        Ok(db) => db,
        Err(UnlockError::Sqlite(rusqlite::Error::SqliteFailure(error, _)))
            if error.code == ErrorCode::NotADatabase =>
        {
            set_aside(path)?;
            unlock(path, key).map_err(|error| match error {
                UnlockError::Sqlite(error) => fail(error),
                UnlockError::Secret(error) => error,
            })?
        }
        Err(UnlockError::Sqlite(error)) => return Err(fail(error)),
        Err(UnlockError::Secret(error)) => return Err(error),
    };
    db.pragma_update(None, "temp_store", "MEMORY")
        .map_err(fail)?;
    db.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get::<_, String>(0))
        .map_err(fail)?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema (owner TEXT PRIMARY KEY, version INTEGER NOT NULL)",
    )
    .map_err(fail)?;
    let done: i64 = db
        .query_row(
            "SELECT version FROM schema WHERE owner = ?1",
            params![owner],
            |row| row.get(0),
        )
        .optional()
        .map_err(fail)?
        .unwrap_or(0);
    for (version, migration) in (1_i64..)
        .zip(migrations)
        .skip(usize::try_from(done).unwrap_or(0))
    {
        let transaction = db.transaction().map_err(fail)?;
        transaction.execute_batch(migration).map_err(fail)?;
        transaction
            .execute(
                "INSERT INTO schema (owner, version) VALUES (?1, ?2)
                 ON CONFLICT (owner) DO UPDATE SET version = excluded.version",
                params![owner, version],
            )
            .map_err(fail)?;
        transaction.commit().map_err(fail)?;
        info!(owner, version, "migrated the database");
    }
    Ok(db)
}

#[cfg(test)]
#[path = "db_test.rs"]
mod tests;
