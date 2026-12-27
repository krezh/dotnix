use std::path::Path;
use std::sync::atomic::AtomicBool;

use serde::Deserialize;

use super::super::items::shown_volumes;
use super::endpoint::{PODMAN, endpoint};
use super::scan::still_unused;
use crate::cleanup::CleanupGroup;

pub fn clean(group: &CleanupGroup, cancellation: &AtomicBool) -> Result<u64, String> {
    clean_at(&endpoint()?, &shown_volumes(group), cancellation)
}

fn clean_at(socket: &Path, shown: &[&str], cancellation: &AtomicBool) -> Result<u64, String> {
    let mut reclaimed = 0_u64;
    for (volume, size) in still_unused(socket, shown, cancellation)? {
        PODMAN.remove_volume(socket, &volume, cancellation)?;
        reclaimed = reclaimed.saturating_add(size);
    }

    let report: Pruned = PODMAN.prune(
        socket,
        "system/prune?all=true&volumes=false",
        "Podman cleanup",
        cancellation,
    )?;
    for entry in [
        report.pod_prune_report,
        report.container_prune_reports,
        report.image_prune_reports,
        report.network_prune_reports,
    ]
    .into_iter()
    .flatten()
    .flatten()
    {
        if let Some(error) = entry.err {
            return Err(format!("Cannot prune Podman object {}: {error}", entry.id));
        }
    }
    Ok(reclaimed.saturating_add(report.reclaimed_space))
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Pruned {
    reclaimed_space: u64,
    pod_prune_report: Option<Vec<PruneEntry>>,
    container_prune_reports: Option<Vec<PruneEntry>>,
    image_prune_reports: Option<Vec<PruneEntry>>,
    network_prune_reports: Option<Vec<PruneEntry>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PruneEntry {
    #[serde(alias = "Name")]
    id: String,
    #[serde(alias = "Error")]
    err: Option<serde_json::Value>,
}

#[cfg(test)]
#[path = "clean_test.rs"]
mod tests;
