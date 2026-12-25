//! Picture previews are files in `$XDG_RUNTIME_DIR`, which lives in memory, so nothing copied
//! reaches the disk unencrypted; they are made again from the database after a login.

use std::{
    collections::HashSet,
    fs,
    io::Cursor,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use image::{ImageFormat, ImageReader};
use rusqlite::{Connection, OptionalExtension, params};
use tracing::debug;
use uuid::Uuid;

use super::{
    class::Class,
    entry::{Entry, Kind, files},
    settings::Settings,
};
use crate::{db, paths, supervisor, time::now, wake::Waker};

/// Set by a preview made off the worker once it is in, waking the worker so its list shows it.
#[derive(Clone)]
pub(super) struct Previewed {
    pub(super) done: Arc<AtomicBool>,
    pub(super) wake: Waker,
}

/// Twice the preview pane, for sharp scaling.
const PREVIEW_W: u32 = 860;
const PREVIEW_H: u32 = 720;

/// Only ever append.
const MIGRATIONS: &[&str] = &[
    "
CREATE TABLE clipboard (
    id INTEGER PRIMARY KEY,
    hash TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL,
    mime TEXT NOT NULL,
    data BLOB NOT NULL,
    text TEXT NOT NULL,
    size INTEGER NOT NULL,
    width INTEGER,
    height INTEGER,
    created INTEGER NOT NULL,
    used INTEGER NOT NULL
);
CREATE INDEX clipboard_used ON clipboard (used DESC);
",
    "
ALTER TABLE clipboard ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
",
];

static DB: db::Owner = db::Owner::new("clipboard", MIGRATIONS);

/// How much of an entry's text is kept for searching and previews.
const SEARCHED: usize = 4096;
const PREVIEWED_FILE: u64 = 64 * 1024 * 1024;

pub(super) struct Clip {
    pub(super) kind: Kind,
    pub(super) mime: String,
    pub(super) data: Vec<u8>,
}

pub(super) struct Store {
    db: Connection,
    previews: PathBuf,
    previewed: Option<Previewed>,
}

/// The picture's size, from its header alone.
fn dimensions(data: Option<&[u8]>, file: Option<&Path>) -> Option<(u32, u32)> {
    match (data, file) {
        (Some(data), _) => ImageReader::new(Cursor::new(data))
            .with_guessed_format()
            .ok()?
            .into_dimensions()
            .ok(),
        (None, Some(file)) if fs::metadata(file).ok()?.len() <= PREVIEWED_FILE => {
            ImageReader::open(file)
                .ok()?
                .with_guessed_format()
                .ok()?
                .into_dimensions()
                .ok()
        }
        _ => None,
    }
}

/// The picture's size, when it was one.
fn write_preview(path: &Path, data: Option<&[u8]>, file: Option<&Path>) -> Option<(u32, u32)> {
    let picture = match (data, file) {
        (Some(data), _) => image::load_from_memory(data).ok()?,
        (None, Some(file)) if fs::metadata(file).ok()?.len() <= PREVIEWED_FILE => {
            image::open(file).ok()?
        }
        _ => return None,
    };
    let size = (picture.width(), picture.height());
    if !path.exists() {
        let preview = picture.thumbnail(PREVIEW_W, PREVIEW_H);
        let unfinished = path.with_extension(format!("{}.part", Uuid::new_v4().simple()));
        let written = preview
            .save_with_format(&unfinished, ImageFormat::Png)
            .map_err(|error| error.to_string())
            .and_then(|()| fs::rename(&unfinished, path).map_err(|error| error.to_string()));
        if let Err(error) = written {
            let _ = fs::remove_file(&unfinished);
            debug!("cannot write a clipboard preview: {error}");
        }
    }
    Some(size)
}

fn preview_in(previews: &Path, hash: &str) -> PathBuf {
    previews.join(format!("{hash}-{PREVIEW_W}x{PREVIEW_H}.png"))
}

/// Such as after the preview size changed.
fn fill_previews(db: &Connection, previews: &Path) -> rusqlite::Result<()> {
    let hashes: Vec<String> = db
        .prepare("SELECT hash FROM clipboard WHERE kind != 'text' ORDER BY used DESC")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for hash in hashes {
        let preview = preview_in(previews, &hash);
        if preview.exists() {
            continue;
        }
        let row: Option<(String, Vec<u8>)> = db
            .query_row(
                "SELECT kind, data FROM clipboard WHERE hash = ?1",
                params![hash],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let Some((kind, data)) = row else {
            continue;
        };
        match Kind::parse(&kind) {
            Some(Kind::Image) => write_preview(&preview, Some(&data), None),
            Some(Kind::Files) => files(&data)
                .first()
                .and_then(|first| write_preview(&preview, None, Some(first))),
            _ => None,
        };
    }
    Ok(())
}

impl Store {
    pub(super) fn open(previewed: Option<Previewed>) -> Result<Self, String> {
        if let Some(unencrypted) = paths::cache().map(|cache| cache.join("clipboard")) {
            let _ = fs::remove_dir_all(unencrypted);
        }
        let previews = paths::runtime()
            .ok_or("XDG_RUNTIME_DIR is not set")?
            .join("clipboard");
        fs::create_dir_all(&previews)
            .map_err(|error| format!("cannot create {}: {error}", previews.display()))?;
        let db = DB.open()?;
        if let Some(previewed) = previewed.clone() {
            let previews = previews.clone();
            supervisor::spawn("island-clipboard-previews", move || {
                let filled = DB.open().and_then(|db| {
                    fill_previews(&db, &previews).map_err(|error| error.to_string())
                });
                if let Err(error) = filled {
                    debug!("cannot fill in clipboard previews: {error}");
                }
                previewed.done.store(true, Ordering::Relaxed);
                previewed.wake.wake();
            });
        }
        Ok(Self {
            db,
            previews,
            previewed,
        })
    }

    pub(super) fn drop_orphans(&self) -> rusqlite::Result<()> {
        let kept: HashSet<String> = self
            .db
            .prepare("SELECT hash FROM clipboard")?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for entry in fs::read_dir(&self.previews).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let hash = name.to_str().and_then(|name| name.split('-').next());
            if hash.is_some_and(|hash| !kept.contains(hash)) {
                let _ = fs::remove_file(entry.path());
            }
        }
        Ok(())
    }

    fn preview_path(&self, hash: &str) -> PathBuf {
        preview_in(&self.previews, hash)
    }

    /// Makes a picture's preview off the worker, so decoding it never holds up the next copy.
    fn preview_later(&self, path: PathBuf, data: Option<Vec<u8>>, file: Option<PathBuf>) {
        if path.exists() {
            return;
        }
        let previewed = self.previewed.clone();
        supervisor::spawn("island-clipboard-preview", move || {
            if write_preview(&path, data.as_deref(), file.as_deref()).is_some()
                && let Some(previewed) = previewed
            {
                previewed.done.store(true, Ordering::Relaxed);
                previewed.wake.wake();
            }
        });
    }

    /// Moves it to the top when it is already kept.
    pub(super) fn insert(&self, clip: &Clip) -> rusqlite::Result<()> {
        let hash = Uuid::new_v5(&Uuid::NAMESPACE_OID, &clip.data)
            .simple()
            .to_string();
        let preview = self.preview_path(&hash);
        let (text, size) = match clip.kind {
            Kind::Text => (String::from_utf8_lossy(&clip.data).into_owned(), None),
            Kind::Image => {
                let size = dimensions(Some(&clip.data), None);
                if size.is_some() {
                    self.preview_later(preview, Some(clip.data.clone()), None);
                }
                (String::new(), size)
            }
            Kind::Files => {
                let paths = files(&clip.data);
                let size = paths
                    .first()
                    .and_then(|first| dimensions(None, Some(first)));
                if size.is_some() {
                    self.preview_later(preview, None, paths.first().cloned());
                }
                let names: Vec<String> = paths
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect();
                (names.join("\n"), size)
            }
        };
        let now = self.next_use()?;
        self.db.execute(
            "INSERT INTO clipboard (hash, kind, mime, data, text, size, width, height, created, used)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)
             ON CONFLICT (hash) DO UPDATE SET used = excluded.used",
            params![
                hash,
                clip.kind.word(),
                clip.mime,
                clip.data,
                text,
                clip.data.len() as i64,
                size.map(|(width, _)| width),
                size.map(|(_, height)| height),
                now,
            ],
        )?;
        Ok(())
    }

    pub(super) fn list(&self) -> rusqlite::Result<Vec<Entry>> {
        let mut statement = self.db.prepare(
            "SELECT id, hash, kind, mime, substr(text, 1, ?1), length(text), size, width, height, used,
                pinned
             FROM clipboard ORDER BY used DESC, id DESC",
        )?;
        let rows = statement.query_map(params![SEARCHED as i64], |row| {
            let hash: String = row.get(1)?;
            let kind: String = row.get(2)?;
            let width: Option<u32> = row.get(7)?;
            let height: Option<u32> = row.get(8)?;
            let kind = Kind::parse(&kind).unwrap_or(Kind::Text);
            let text: String = row.get(4)?;
            Ok(Entry {
                id: row.get(0)?,
                kind,
                class: Class::of(kind, &text),
                mime: row.get(3)?,
                text,
                chars: row.get(5)?,
                size: row.get(6)?,
                dimensions: width.zip(height),
                used: row.get(9)?,
                pinned: row.get(10)?,
                preview: Some(self.preview_path(&hash)).filter(|path| path.exists()),
            })
        })?;
        rows.collect()
    }

    pub(super) fn get(&self, id: i64) -> rusqlite::Result<Option<Clip>> {
        self.db
            .query_row(
                "SELECT kind, mime, data FROM clipboard WHERE id = ?1",
                params![id],
                |row| {
                    let kind: String = row.get(0)?;
                    Ok(Clip {
                        kind: Kind::parse(&kind).unwrap_or(Kind::Text),
                        mime: row.get(1)?,
                        data: row.get(2)?,
                    })
                },
            )
            .optional()
    }

    pub(super) fn newest(&self) -> rusqlite::Result<Option<i64>> {
        self.db
            .query_row(
                "SELECT id FROM clipboard ORDER BY used DESC, id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
    }

    pub(super) fn touch(&self, id: i64) -> rusqlite::Result<()> {
        self.db.execute(
            "UPDATE clipboard SET used = ?1 WHERE id = ?2",
            params![self.next_use()?, id],
        )?;
        Ok(())
    }

    fn next_use(&self) -> rusqlite::Result<i64> {
        self.db.query_row(
            "SELECT COALESCE(MAX(used) + 1, ?1) FROM clipboard WHERE used BETWEEN ?1 AND ?1 + 60",
            params![now()],
            |row| row.get(0),
        )
    }

    pub(super) fn delete(&self, id: i64) -> rusqlite::Result<()> {
        let hash: Option<String> = self
            .db
            .query_row(
                "SELECT hash FROM clipboard WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(hash) = hash {
            self.db
                .execute("DELETE FROM clipboard WHERE id = ?1", params![id])?;
            let _ = fs::remove_file(self.preview_path(&hash));
        }
        Ok(())
    }

    pub(super) fn pin(&self, id: i64, pinned: bool) -> rusqlite::Result<()> {
        self.db.execute(
            "UPDATE clipboard SET pinned = ?1 WHERE id = ?2",
            params![pinned, id],
        )?;
        Ok(())
    }

    /// Keeps what is pinned.
    pub(super) fn clear(&self) -> rusqlite::Result<()> {
        let ids: Vec<i64> = self
            .db
            .prepare("SELECT id FROM clipboard WHERE pinned = 0")?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for id in ids {
            self.delete(id)?;
        }
        Ok(())
    }

    /// What is pinned neither counts toward the limits nor goes.
    pub(super) fn prune(&self, settings: &Settings) -> rusqlite::Result<()> {
        let rows: Vec<(i64, i64)> = self
            .db
            .prepare("SELECT id, size FROM clipboard WHERE pinned = 0 ORDER BY used DESC, id DESC")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let budget = i64::try_from(settings.history.max_total_mb.saturating_mul(1024 * 1024))
            .unwrap_or(i64::MAX);
        let mut total = 0_i64;
        for (index, (id, size)) in rows.into_iter().enumerate() {
            total = total.saturating_add(size);
            if index >= settings.history.max_entries || total > budget {
                self.delete(id)?;
            }
        }
        Ok(())
    }
}
