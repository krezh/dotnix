use std::collections::HashSet;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;

use super::model::{CleanupGroup, CleanupItem};
use super::run::Freed;

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// `directory` with every link resolved, if it is a directory whose entries are safe to delete:
/// never the filesystem root, the home directory, or a directory containing the home directory.
pub fn cleanup_root(directory: &Path, home: &Path) -> Option<PathBuf> {
    let root = fs::canonicalize(directory).ok()?;
    if !root.is_dir() || root.parent().is_none() {
        return None;
    }
    let home = fs::canonicalize(home).ok()?;
    (!home.starts_with(&root)).then_some(root)
}

/// Where `path` itself is: its parent with every link resolved, joined with its name. A link at
/// `path` is not followed, since deleting it removes only the link.
pub fn resolved(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?;
    Some(fs::canonicalize(path.parent()?).ok()?.join(name))
}

/// Whether `path` lies inside `home`, as it really is on disk.
pub fn inside_home(path: &Path, home: &Path) -> bool {
    let (Some(path), Ok(home)) = (resolved(path), fs::canonicalize(home)) else {
        return false;
    };
    path.starts_with(&home) && path != home
}

pub fn directory_size(path: &Path, cancellation: &AtomicBool) -> io::Result<u64> {
    let mut total = 0_u64;
    let mut linked = HashSet::new();
    let mut pending = vec![path.to_owned()];
    while let Some(directory) = pending.pop() {
        if cancellation.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "scan cancelled"));
        }
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for entry in entries.flatten() {
            let metadata = match entry.file_type() {
                Ok(kind) if kind.is_symlink() => continue,
                Ok(kind) if kind.is_dir() => {
                    pending.push(entry.path());
                    continue;
                }
                Ok(_) => entry.metadata(),
                Err(error) => Err(error),
            };
            if let Ok(metadata) = metadata
                && (metadata.nlink() == 1 || linked.insert((metadata.dev(), metadata.ino())))
            {
                total = total.saturating_add(metadata.len());
            }
        }
    }
    Ok(total)
}

pub fn item_for_path(
    path: PathBuf,
    root: &Path,
    label: impl Into<String>,
    cancellation: &AtomicBool,
) -> Option<CleanupItem> {
    let metadata = fs::symlink_metadata(&path).ok()?;
    let bytes = if metadata.file_type().is_symlink() {
        0
    } else if metadata.is_dir() {
        directory_size(&path, cancellation).ok()?
    } else {
        metadata.len()
    };
    Some(CleanupItem {
        label: label.into(),
        detail: display_path(&path, root),
        bytes: Some(bytes),
        path: Some(path),
    })
}
pub fn items_for_paths(
    candidates: Vec<(PathBuf, String)>,
    root: &Path,
    cancellation: &AtomicBool,
) -> Vec<CleanupItem> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let worker_count = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4)
        .min(candidates.len());
    let work = Mutex::new(candidates.into_iter());
    thread::scope(|scope| {
        let workers = (0..worker_count)
            .map(|_| {
                scope.spawn(|| {
                    let mut items = Vec::new();
                    loop {
                        let candidate = work.lock().expect("cleanup work queue poisoned").next();
                        let Some((path, label)) = candidate else {
                            break;
                        };
                        if cancellation.load(Ordering::Relaxed) {
                            break;
                        }
                        if let Some(item) = item_for_path(path, root, label, cancellation) {
                            items.push(item);
                        }
                    }
                    items
                })
            })
            .collect::<Vec<_>>();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap())
            .collect()
    })
}

/// Removes the group's items that `permitted` still allows, refusing the rest. The home directory,
/// and anything containing it, is always refused.
pub fn clean_group(
    group: &CleanupGroup,
    permitted: &(dyn Fn(&Path) -> bool + Sync),
    cancellation: &AtomicBool,
    freed: &Freed,
) -> Result<u64, String> {
    let home = fs::canonicalize(home().ok_or("HOME is unavailable")?)
        .map_err(|error| format!("cannot resolve HOME: {error}"))?;
    if group.items.is_empty() {
        return Ok(0);
    }
    let worker_count = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4)
        .min(group.items.len());
    let next = AtomicUsize::new(0);
    let results = thread::scope(|scope| {
        (0..worker_count)
            .map(|_| {
                scope.spawn(|| {
                    let mut removed = 0_u64;
                    let mut failures = Vec::new();
                    loop {
                        if cancellation.load(Ordering::Relaxed) {
                            break;
                        }
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = group.items.get(index) else {
                            break;
                        };
                        let Some(path) = item.path.as_ref() else {
                            continue;
                        };
                        let real = resolved(path);
                        if real.is_none() && fs::symlink_metadata(path).is_err() {
                            continue;
                        }
                        if real.is_none_or(|real| home.starts_with(real)) || !permitted(path) {
                            failures.push(format!("refused unsafe path {}", path.display()));
                            continue;
                        }
                        match remove_counted(path, item.bytes.unwrap_or(0), freed) {
                            Ok(()) => {
                                removed = removed.saturating_add(item.bytes.unwrap_or(0));
                            }
                            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                            Err(error) => failures.push(format!("{}: {error}", path.display())),
                        }
                    }
                    (removed, failures)
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect::<Vec<_>>()
    });
    if cancellation.load(Ordering::Relaxed) {
        return Err(crate::command::CANCELLED.to_owned());
    }
    let mut removed = 0_u64;
    let mut failures = Vec::new();
    for (worker_removed, mut worker_failures) in results {
        removed = removed.saturating_add(worker_removed);
        failures.append(&mut worker_failures);
    }
    if failures.is_empty() {
        Ok(removed)
    } else {
        Err(format!(
            "removed {} item(s), but {} path(s) failed: {}",
            group.items.len().saturating_sub(failures.len()),
            failures.len(),
            failures[0]
        ))
    }
}

/// Removes `path` and records `bytes` as freed on its filesystem.
pub fn remove_counted(path: &Path, bytes: u64, freed: &Freed) -> io::Result<()> {
    let device = fs::symlink_metadata(path)?.dev();
    remove_path(path)?;
    freed.record(device, bytes);
    Ok(())
}

fn remove_path(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.is_dir() && !metadata.file_type().is_symlink() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

pub fn display_path(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .map(|relative| format!("~/{}", relative.display()))
        .unwrap_or_else(|_| path.display().to_string())
}

#[cfg(test)]
#[path = "filesystem_test.rs"]
mod tests;
