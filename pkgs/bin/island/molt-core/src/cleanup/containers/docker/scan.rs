use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;

use super::super::items::{self, UNUSED_VOLUME, item, short_id};
use super::endpoint::{DOCKER, endpoint};
use crate::cleanup::{CleanupGroup, CleanupItem, CleanupKind};
use crate::units::duration_text;

pub fn scan(cancellation: &AtomicBool) -> CleanupGroup {
    match endpoint() {
        Ok(socket) => scan_at(&socket, cancellation),
        Err(error) => CleanupGroup::unavailable(CleanupKind::Docker, error),
    }
}

fn scan_at(socket: &Path, cancellation: &AtomicBool) -> CleanupGroup {
    let usage: DiskUsage = match DOCKER.usage(socket, cancellation) {
        Ok(usage) => usage,
        Err(error) => return CleanupGroup::unavailable(CleanupKind::Docker, error),
    };

    CleanupGroup {
        kind: CleanupKind::Docker,
        available: true,
        reclaimable: usage.reclaimable(),
        items: usage.items(now_secs()),
        note: Some(
            "Removes unused images, stopped containers with their unnamed volumes, build cache and the volumes listed here. A named volume any container uses, running or stopped, is kept."
                .to_owned(),
        ),
        volumes: Vec::new(),
    }
}

/// The named volumes of `shown` that no container uses now, with their sizes, read before
/// anything is removed: a stopped container's volume is in use until that container goes.
pub(super) fn still_unused(
    socket: &Path,
    shown: &[&str],
    cancellation: &AtomicBool,
) -> Result<Vec<(String, u64)>, String> {
    if shown.is_empty() {
        return Ok(Vec::new());
    }
    let usage: DiskUsage = DOCKER.usage(socket, cancellation)?;
    Ok(usage
        .volume_usage
        .items
        .into_iter()
        .filter(|volume| volume.usage_data.ref_count == 0 && shown.contains(&volume.name.as_str()))
        .map(|volume| {
            let size = u64::try_from(volume.usage_data.size).unwrap_or(0);
            (volume.name, size)
        })
        .collect())
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct DiskUsage {
    image_usage: Usage<Image>,
    container_usage: Usage<Container>,
    volume_usage: Usage<Volume>,
    build_cache_usage: Usage<BuildCache>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Usage<T> {
    reclaimable: u64,
    items: Vec<T>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Image {
    id: String,
    repo_tags: Vec<String>,
    created: i64,
    size: i64,
    containers: i64,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Container {
    id: String,
    names: Vec<String>,
    size_rw: i64,
    state: String,
    status: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct Volume {
    name: String,
    usage_data: VolumeUsageData,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct VolumeUsageData {
    size: i64,
    ref_count: i64,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct BuildCache {
    #[serde(rename = "ID")]
    id: String,
    description: String,
    in_use: bool,
    size: i64,
}

impl DiskUsage {
    fn reclaimable(&self) -> u64 {
        [
            self.image_usage.reclaimable,
            self.container_usage.reclaimable,
            self.volume_usage.reclaimable,
            self.build_cache_usage.reclaimable,
        ]
        .into_iter()
        .fold(0, u64::saturating_add)
    }

    fn items(self, now: i64) -> Vec<CleanupItem> {
        let images = self
            .image_usage
            .items
            .into_iter()
            .filter(|image| image.containers == 0)
            .map(|image| {
                let id = short_id(&image.id);
                let label = image
                    .repo_tags
                    .iter()
                    .find(|tag| *tag != "<none>:<none>")
                    .map_or_else(|| id.to_owned(), Clone::clone);
                let age = u64::try_from(now.saturating_sub(image.created)).unwrap_or(0);
                item(
                    label,
                    format!("Unused image · {} old · {id}", duration_text(age)),
                    image.size,
                )
            });
        let containers = self
            .container_usage
            .items
            .into_iter()
            .filter(|container| container.state != "running")
            .map(|container| {
                let label = container
                    .names
                    .first()
                    .map(|name| name.trim_start_matches('/').to_owned())
                    .unwrap_or_else(|| short_id(&container.id).to_owned());
                item(
                    label,
                    format!("Stopped container · {}", container.status),
                    container.size_rw,
                )
            });
        let volumes = self
            .volume_usage
            .items
            .into_iter()
            .filter(|volume| volume.usage_data.ref_count == 0)
            .map(|volume| {
                item(
                    volume.name,
                    UNUSED_VOLUME.to_owned(),
                    volume.usage_data.size,
                )
            });
        let caches = self
            .build_cache_usage
            .items
            .into_iter()
            .filter(|cache| !cache.in_use)
            .map(|cache| {
                item(
                    short_id(&cache.id).to_owned(),
                    format!("Build cache · {}", cache.description),
                    cache.size,
                )
            });

        let mut items: Vec<CleanupItem> = images
            .chain(containers)
            .chain(volumes)
            .chain(caches)
            .collect();
        items::sort(&mut items);
        items
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}

#[cfg(test)]
#[path = "scan_test.rs"]
mod tests;
