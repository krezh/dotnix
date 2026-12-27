use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use serde::Deserialize;

use super::super::items::{self, UNUSED_VOLUME, item, short_id};
use super::endpoint::{PODMAN, endpoint};
use crate::cleanup::{CleanupGroup, CleanupKind};

pub fn scan(cancellation: &AtomicBool) -> CleanupGroup {
    endpoint()
        .and_then(|socket| PODMAN.usage(&socket, cancellation))
        .map(DiskUsage::group)
        .unwrap_or_else(|error| CleanupGroup::unavailable(CleanupKind::Podman, error))
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DiskUsage {
    images: Vec<Image>,
    containers: Vec<Container>,
    volumes: Vec<Volume>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Image {
    #[serde(rename = "ImageID")]
    id: String,
    repository: String,
    tag: String,
    containers: i64,
    unique_size: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Container {
    names: String,
    status: String,
    #[serde(rename = "RWSize")]
    rw_size: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Volume {
    volume_name: String,
    links: i64,
    size: i64,
}

impl DiskUsage {
    fn group(self) -> CleanupGroup {
        let mut items = Vec::new();
        // Podman can return one record per tag. Count each image's unique layers once.
        let mut seen = HashSet::new();
        for image in self.images {
            if image.containers != 0 || !seen.insert(image.id.clone()) {
                continue;
            }
            let id = short_id(&image.id);
            let label = if image.repository.is_empty() || image.repository == "<none>" {
                id.to_owned()
            } else if image.tag.is_empty() {
                image.repository
            } else {
                format!("{}:{}", image.repository, image.tag)
            };
            items.push(item(
                label,
                format!("Unused image · {id}"),
                image.unique_size,
            ));
        }
        for container in self.containers {
            if matches!(
                container.status.as_str(),
                "created" | "initialized" | "stopped" | "exited"
            ) {
                items.push(item(
                    container.names,
                    format!("Container · {}", container.status),
                    container.rw_size,
                ));
            }
        }
        for volume in self.volumes {
            if volume.links == 0 {
                items.push(item(
                    volume.volume_name,
                    UNUSED_VOLUME.to_owned(),
                    volume.size,
                ));
            }
        }
        items::sort(&mut items);
        CleanupGroup {
            kind: CleanupKind::Podman,
            available: true,
            reclaimable: items
                .iter()
                .filter_map(|item| item.bytes)
                .fold(0, u64::saturating_add),
            items,
            note: Some(
                "Removes stopped containers, unused pods, networks and images, and only the listed volumes that are still unused. Shared image layers are excluded from the estimate."
                    .to_owned(),
            ),
            volumes: Vec::new(),
        }
    }
}

pub(super) fn still_unused(
    socket: &Path,
    shown: &[&str],
    cancellation: &AtomicBool,
) -> Result<Vec<(String, u64)>, String> {
    if shown.is_empty() {
        return Ok(Vec::new());
    }
    let usage: DiskUsage = PODMAN.usage(socket, cancellation)?;
    Ok(usage
        .volumes
        .into_iter()
        .filter(|volume| volume.links == 0 && shown.contains(&volume.volume_name.as_str()))
        .map(|volume| (volume.volume_name, u64::try_from(volume.size).unwrap_or(0)))
        .collect())
}

#[cfg(test)]
#[path = "scan_test.rs"]
mod tests;
