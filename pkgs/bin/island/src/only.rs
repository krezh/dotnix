//! What there may be only one of on each display, kept by a lock on a file that lasts for as long as
//! the file is held, however its holder ends.

use std::{
    env,
    fs::{File, OpenOptions, TryLockError},
    path::{Path, PathBuf},
};

use crate::{paths, profile};

fn path(what: &str) -> Option<PathBuf> {
    let display = env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".to_owned());
    let name = display.replace('/', "-");
    Some(paths::runtime_root()?.join(format!("{}-{what}-{name}", profile::folder())))
}

fn map_hold(
    file: File,
    path: &Path,
    result: Result<(), TryLockError>,
) -> Result<Option<File>, String> {
    match result {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(format!("{}: {error}", path.display())),
    }
}

fn map_held(file: File, result: Result<(), TryLockError>) -> Option<File> {
    match result {
        Err(TryLockError::WouldBlock) => Some(file),
        Ok(()) | Err(TryLockError::Error(_)) => None,
    }
}

fn hold_at(path: &Path) -> Result<Option<File>, String> {
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let result = file.try_lock();
    map_hold(file, path, result)
}

fn held_at(path: &Path) -> Option<File> {
    let file = File::open(path).ok()?;
    let result = file.try_lock_shared();
    map_held(file, result)
}

/// Makes this the only `what` for as long as the file is kept; `None` if there already is one.
pub fn hold(what: &str) -> Result<Option<File>, String> {
    let path = path(what).ok_or("XDG_RUNTIME_DIR is not set")?;
    hold_at(&path)
}

/// The file of the `what` there is now, if there is one.
pub fn held(what: &str) -> Option<File> {
    held_at(&path(what)?)
}

#[cfg(test)]
#[path = "only_test.rs"]
mod tests;
