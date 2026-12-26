#![forbid(unsafe_code)]

use super::sensors::first_dir;
use super::sources::{read_text, read_u64};
use super::stats::{Drive, DrivePart, Partition};
use std::fs;
use std::path::{Path, PathBuf};

const SECTOR: u64 = 512;

pub(super) struct Mount {
    pub(super) mount: String,
    pub(super) device: String,
}

/// Physical drives only, not their partitions.
pub(super) fn read_disks(disks: &[String]) -> Option<(u64, u64)> {
    let stats = fs::read_to_string("/proc/diskstats").ok()?;
    let mut totals = (0u64, 0u64);
    for line in stats.lines() {
        let mut fields = line.split_whitespace();
        let Some(name) = fields.nth(2) else {
            continue;
        };
        if !disks.iter().any(|disk| disk == name) {
            continue;
        }
        let Some(read) = fields.nth(2).and_then(|field| field.parse::<u64>().ok()) else {
            continue;
        };
        let Some(written) = fields.nth(3).and_then(|field| field.parse::<u64>().ok()) else {
            continue;
        };
        totals.0 += read * SECTOR;
        totals.1 += written * SECTOR;
    }
    Some(totals)
}

fn statvfs_bytes(frsize: u64, blocks: u64, bavail: u64) -> Option<(u64, u64)> {
    let total = blocks.checked_mul(frsize)?;
    let available = bavail.checked_mul(frsize)?;
    Some((total.saturating_sub(available), total))
}

/// Bytes used and in all on the filesystem holding `path`.
pub fn statvfs(path: &str) -> Option<(u64, u64)> {
    let stat = rustix::fs::statvfs(path).ok()?;
    statvfs_bytes(stat.f_frsize, stat.f_blocks, stat.f_bavail)
}

/// The partition behind a device path, following device-mapper (LUKS, LVM) to what it sits on.
fn backing_partition(device: &str) -> String {
    let resolved = Path::new(device)
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from(device));
    let mut name = resolved.file_name().map_or_else(
        || device.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    for _ in 0..4 {
        if !name.starts_with("dm-") {
            break;
        }
        match first_dir(&Path::new("/sys/block").join(&name).join("slaves")) {
            Some(slave) => {
                name = slave
                    .file_name()
                    .map_or(name, |slave| slave.to_string_lossy().into_owned())
            }
            None => break,
        }
    }
    name
}

/// A path from `/proc/mounts`, where the kernel writes a space, tab, newline and backslash as
/// `\040`, `\011`, `\012` and `\134`.
pub(super) fn unescaped(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = bytes
            .get(at + 1..at + 4)
            .filter(|_| bytes[at] == b'\\')
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        match code {
            Some(byte) => {
                out.push(byte);
                at += 4;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn mounts() -> Vec<Mount> {
    const TYPES: [&str; 7] = ["ext4", "btrfs", "xfs", "f2fs", "zfs", "bcachefs", "vfat"];
    // The name a partition is shown under when it is mounted in several places; with an
    // impermanent root, /persist is what the partition is for.
    let rank = |mount: &str| match mount {
        "/" => 0,
        "/persist" => 1,
        "/nix" => 2,
        "/home" => 3,
        "/boot" => 1000,
        other => 4 + other.len(),
    };
    let mut best: Vec<(String, Mount)> = Vec::new();
    for line in fs::read_to_string("/proc/mounts")
        .unwrap_or_default()
        .lines()
    {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [device, mount, kind, ..] = fields[..] else {
            continue;
        };
        if !TYPES.contains(&kind) || !device.starts_with("/dev/") {
            continue;
        }
        let mount = unescaped(mount);
        match best.iter_mut().find(|(known, _)| known == device) {
            Some((_, current)) if rank(&mount) < rank(&current.mount) => current.mount = mount,
            Some(_) => {}
            None => best.push((
                device.to_owned(),
                Mount {
                    mount,
                    device: backing_partition(device),
                },
            )),
        }
    }
    let mut mounts: Vec<Mount> = best.into_iter().map(|(_, mount)| mount).collect();
    mounts.sort_by_key(|mount| (rank(&mount.mount), mount.mount.clone()));
    mounts
}

/// Real block-backed mount points worth watching for low free space, excluding boot partitions.
pub fn disk_mounts() -> Vec<String> {
    mounts()
        .into_iter()
        .map(|mount| mount.mount)
        .filter(|mount| mount != "/boot" && !mount.starts_with("/boot/"))
        .collect()
}

pub(super) fn drives(partitions: &[Partition]) -> Vec<Drive> {
    let skip = ["loop", "ram", "zram", "dm-", "sr", "md", "nbd"];
    let mut drives: Vec<Drive> = fs::read_dir("/sys/block")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if skip.iter().any(|prefix| name.starts_with(prefix)) {
                return None;
            }
            let dir = entry.path();
            let size = read_u64(&dir.join("size")).unwrap_or(0) * SECTOR;
            if size == 0 {
                return None;
            }
            let mut parts: Vec<(String, DrivePart)> = fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|part| part.path().join("partition").exists())
                .map(|part| {
                    let part_name = part.file_name().to_string_lossy().into_owned();
                    let mount = partitions
                        .iter()
                        .find(|partition| partition.device == part_name)
                        .map(|partition| partition.mount.clone());
                    (
                        part_name,
                        DrivePart {
                            size: read_u64(&part.path().join("size")).unwrap_or(0) * SECTOR,
                            mount,
                        },
                    )
                })
                .collect();
            parts.sort_by(|a, b| a.0.cmp(&b.0));
            Some(Drive {
                model: read_text(dir.join("device/model")),
                name,
                size,
                parts: parts.into_iter().map(|(_, part)| part).collect(),
            })
        })
        .collect();
    drives.sort_by(|a, b| a.name.cmp(&b.name));
    drives
}

#[cfg(test)]
#[path = "disks_test.rs"]
mod tests;
