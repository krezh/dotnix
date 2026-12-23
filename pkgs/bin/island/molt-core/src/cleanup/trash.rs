use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use super::filesystem::{clean_group, cleanup_root, home, items_for_paths};
use super::model::{CleanupGroup, CleanupKind};
use super::run::Freed;

pub fn scan(cancellation: &AtomicBool) -> CleanupGroup {
    let Some(home) = home() else {
        return CleanupGroup::unavailable(CleanupKind::Trash, "HOME is unavailable");
    };
    let mut items = items_for_paths(candidates(&home, &trash(&home)), &home, cancellation);
    items.sort_by(|left, right| {
        right
            .bytes
            .cmp(&left.bytes)
            .then_with(|| left.label.cmp(&right.label))
    });
    let reclaimable = items.iter().filter_map(|item| item.bytes).sum();
    CleanupGroup {
        kind: CleanupKind::Trash,
        available: true,
        reclaimable,
        items,
        note: None,
        volumes: Vec::new(),
    }
}

/// Removes the group's entries that are still in the trash now, refusing anything else.
pub fn clean(
    group: &CleanupGroup,
    cancellation: &AtomicBool,
    freed: &Freed,
) -> Result<u64, String> {
    let home = home().ok_or("HOME is unavailable")?;
    let listed = candidates(&home, &trash(&home))
        .into_iter()
        .map(|(path, _)| path)
        .collect::<HashSet<_>>();
    clean_group(group, &|path| listed.contains(path), cancellation, freed)
}

fn trash(home: &Path) -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"))
        .join("Trash")
}

/// The entries of the trash's `files` and `info`, when each is safe to clean.
fn candidates(home: &Path, trash: &Path) -> Vec<(PathBuf, String)> {
    let mut candidates = Vec::new();
    for (directory, prefix) in [
        (trash.join("files"), "Trash"),
        (trash.join("info"), "Metadata"),
    ] {
        if cleanup_root(&directory, home).is_none() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            candidates.push((entry.path(), format!("{prefix} · {name}")));
        }
    }
    candidates
}

#[cfg(test)]
#[path = "trash_test.rs"]
mod tests;
