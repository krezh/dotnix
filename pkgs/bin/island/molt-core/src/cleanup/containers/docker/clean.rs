use std::path::Path;
use std::sync::atomic::AtomicBool;

use serde::Deserialize;

use super::super::items::shown_volumes;
use super::endpoint::{DOCKER, endpoint};
use super::scan::still_unused;
use crate::cleanup::CleanupGroup;

/// Prune steps in the order the CLI's `system prune --all --volumes` runs them, plus build cache.
/// Volumes are pruned without `all`, so only anonymous ones go; named ones go one by one, and only
/// those the scan showed.
const PRUNE_STEPS: [(&str, &str); 5] = [
    ("containers/prune", "Docker container cleanup"),
    ("networks/prune", "Docker network cleanup"),
    ("volumes/prune", "Docker volume cleanup"),
    // filters={"dangling":["false"]}: remove every unused image, not only dangling ones.
    (
        "images/prune?filters=%7B%22dangling%22%3A%5B%22false%22%5D%7D",
        "Docker image cleanup",
    ),
    ("build/prune?all=true", "Docker builder cleanup"),
];

pub fn clean(group: &CleanupGroup, cancellation: &AtomicBool) -> Result<u64, String> {
    clean_at(&endpoint()?, &shown_volumes(group), cancellation)
}

fn clean_at(socket: &Path, shown: &[&str], cancellation: &AtomicBool) -> Result<u64, String> {
    let mut reclaimed = 0_u64;
    let mut errors = Vec::new();

    for (volume, size) in still_unused(socket, shown, cancellation)? {
        match DOCKER.remove_volume(socket, &volume, cancellation) {
            Ok(()) => reclaimed = reclaimed.saturating_add(size),
            Err(error) if error == crate::command::CANCELLED => return Err(error),
            Err(error) => errors.push(format!("Docker volume {volume} cleanup failed: {error}")),
        }
    }

    for (path, name) in PRUNE_STEPS {
        match DOCKER.prune::<Pruned>(socket, path, name, cancellation) {
            Ok(pruned) => reclaimed = reclaimed.saturating_add(pruned.space_reclaimed),
            Err(error) if error == crate::command::CANCELLED => return Err(error),
            Err(error) => errors.push(format!("{name} failed: {error}")),
        }
    }

    if errors.is_empty() {
        Ok(reclaimed)
    } else {
        Err(errors.join("; "))
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Pruned {
    space_reclaimed: u64,
}

#[cfg(test)]
#[path = "clean_test.rs"]
mod tests;
