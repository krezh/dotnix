//! Calendars kept on this machine: one `.ics` file, or a folder of them such as vdirsyncer keeps,
//! and hearing when they change.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use tracing::warn;

use crate::{paths, uri};

/// Folders within folders are read this far down.
const DEEPEST: usize = 4;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// Each file and what is in it, in order of their names.
    pub files: Vec<(PathBuf, String)>,
    /// As vdirsyncer keeps them beside the events.
    pub name: Option<String>,
    pub color: Option<String>,
}

/// The path in what was typed: an absolute one, one under `~`, or a `file://` address.
pub fn typed(text: &str) -> Option<PathBuf> {
    let text = text.trim();
    if text.starts_with("file://") {
        return uri::local_path(text).filter(|path| path.is_absolute());
    }
    if let Some(rest) = text.strip_prefix("~/") {
        return Some(paths::home()?.join(rest));
    }
    text.starts_with('/').then(|| PathBuf::from(text))
}

/// `~/calendars/work` for one in the home folder.
pub fn shown(path: &Path) -> String {
    let under = paths::home().and_then(|home| path.strip_prefix(home).ok().map(Path::to_path_buf));
    match under {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// What to call it when it says nothing itself.
pub fn name(path: &Path) -> Option<String> {
    Some(path.file_stem()?.to_string_lossy().into_owned())
}

fn is_calendar(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("ics"))
}

fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.as_encoded_bytes().starts_with(b"."))
}

fn collect(folder: &Path, depth: usize, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if is_hidden(&path) {
            continue;
        }
        if path.is_dir() {
            if depth < DEEPEST {
                collect(&path, depth + 1, files)?;
            }
        } else if is_calendar(&path) {
            files.push(path);
        }
    }
    Ok(())
}

fn beside(folder: &Path, name: &str) -> Option<String> {
    let text = fs::read_to_string(folder.join(name)).ok()?;
    Some(text.trim().to_owned()).filter(|text| !text.is_empty())
}

pub fn read(path: &Path) -> Result<Found, String> {
    let failed = |path: &Path, error: io::Error| format!("cannot read {}: {error}", shown(path));
    let folder = fs::metadata(path)
        .map_err(|error| failed(path, error))?
        .is_dir();
    if !folder {
        let body = fs::read_to_string(path).map_err(|error| failed(path, error))?;
        return Ok(Found {
            files: vec![(path.to_owned(), body)],
            ..Found::default()
        });
    }
    let mut files = Vec::new();
    collect(path, 0, &mut files).map_err(|error| failed(path, error))?;
    files.sort();
    let mut read = Vec::with_capacity(files.len());
    let mut unread = None;
    for file in files {
        match fs::read_to_string(&file) {
            Ok(body) => read.push((file, body)),
            // Taken away since the folder was listed.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                let error = failed(&file, error);
                warn!("{error}");
                unread = Some(error);
            }
        }
    }
    if let Some(error) = unread.filter(|_| read.is_empty()) {
        return Err(error);
    }
    Ok(Found {
        files: read,
        name: beside(path, "displayname"),
        color: beside(path, "color"),
    })
}

/// Calls `changed` when the file, or anything in the folder, does. A file is heard through its
/// folder, as most programs replace it rather than write into it.
pub fn watch(
    path: &Path,
    changed: impl Fn() + Send + 'static,
) -> Result<RecommendedWatcher, String> {
    let folder = path.is_dir();
    let file = (!folder).then(|| path.file_name().map(ToOwned::to_owned));
    let heard = move |event: notify::Result<Event>| {
        // Reading the files is heard too.
        let relevant = event.is_ok_and(|event| {
            !event.kind.is_access()
                && file.as_ref().is_none_or(|file| {
                    event
                        .paths
                        .iter()
                        .any(|path| path.file_name() == file.as_deref())
                })
        });
        if relevant {
            changed();
        }
    };
    let (at, mode) = if folder {
        (path, RecursiveMode::Recursive)
    } else {
        (path.parent().unwrap_or(path), RecursiveMode::NonRecursive)
    };
    let failed = |error: notify::Error| format!("cannot watch {}: {error}", shown(path));
    let mut watcher = notify::recommended_watcher(heard).map_err(failed)?;
    watcher.watch(at, mode).map_err(failed)?;
    Ok(watcher)
}

#[cfg(test)]
#[path = "local_test.rs"]
mod tests;
