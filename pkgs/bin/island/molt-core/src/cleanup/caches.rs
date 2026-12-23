use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::filesystem::{clean_group, cleanup_root, home, items_for_paths};
use super::model::{CleanupGroup, CleanupKind};
use super::run::Freed;

pub fn scan(cancellation: &AtomicBool, keep: &[String]) -> CleanupGroup {
    let Some(home) = home() else {
        return CleanupGroup::unavailable(CleanupKind::Caches, "HOME is unavailable");
    };
    let candidates = candidates(&home, &cache_home(&home), keep, cancellation);
    let mut items = items_for_paths(candidates, &home, cancellation);
    items.sort_by(|left, right| {
        right
            .bytes
            .cmp(&left.bytes)
            .then_with(|| left.detail.cmp(&right.detail))
    });
    let reclaimable = items.iter().filter_map(|item| item.bytes).sum();
    CleanupGroup {
        kind: CleanupKind::Caches,
        available: true,
        reclaimable,
        items,
        note: Some(
            "Caches are recreated by their owning applications and package managers".to_owned(),
        ),
        volumes: Vec::new(),
    }
}

/// Removes the group's caches that are still listed as caches now, refusing anything else.
pub fn clean(
    group: &CleanupGroup,
    keep: &[String],
    cancellation: &AtomicBool,
    freed: &Freed,
) -> Result<u64, String> {
    let home = home().ok_or("HOME is unavailable")?;
    let listed = candidates(&home, &cache_home(&home), keep, cancellation)
        .into_iter()
        .map(|(path, _)| path)
        .collect::<HashSet<_>>();
    clean_group(group, &|path| listed.contains(path), cancellation, freed)
}

fn cache_home(home: &Path) -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".cache"))
}

/// Every cache with its label: the entries of the cache directory but those to `keep`, when it is
/// safe to clean, then package managers' and Flatpak apps' caches.
fn candidates(
    home: &Path,
    cache_home: &Path,
    keep: &[String],
    cancellation: &AtomicBool,
) -> Vec<(PathBuf, String)> {
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();
    if cleanup_root(cache_home, home).is_some() {
        append_children(
            cache_home,
            "Cache",
            cancellation,
            &mut seen,
            &mut candidates,
        );
        candidates.retain(|(path, _)| {
            path.file_name()
                .is_none_or(|name| !keep.iter().any(|kept| name == kept.as_str()))
        });
    }

    for (relative, label) in [
        (".cargo/registry", "Cargo registry"),
        (".cargo/git", "Cargo Git cache"),
        (".gradle/caches", "Gradle cache"),
        (".m2/repository", "Maven repository cache"),
        ("go/pkg/mod", "Go module cache"),
        (".local/share/pnpm/store", "pnpm store"),
        (".bun/install/cache", "Bun package cache"),
    ] {
        append_path(home.join(relative), label, &mut seen, &mut candidates);
    }

    if let Ok(apps) = fs::read_dir(home.join(".var/app")) {
        for app in apps.flatten() {
            let name = app.file_name().to_string_lossy().into_owned();
            append_path(
                app.path().join("cache"),
                format!("Flatpak · {name}"),
                &mut seen,
                &mut candidates,
            );
        }
    }
    candidates
}

fn append_children(
    directory: &Path,
    prefix: &str,
    cancellation: &AtomicBool,
    seen: &mut HashSet<PathBuf>,
    candidates: &mut Vec<(PathBuf, String)>,
) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        if cancellation.load(Ordering::Relaxed) {
            break;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        append_path(entry.path(), format!("{prefix} · {name}"), seen, candidates);
    }
}

fn append_path(
    path: PathBuf,
    label: impl Into<String>,
    seen: &mut HashSet<PathBuf>,
    candidates: &mut Vec<(PathBuf, String)>,
) {
    if seen.insert(path.clone()) {
        candidates.push((path, label.into()));
    }
}

#[cfg(test)]
#[path = "caches_test.rs"]
mod tests;
