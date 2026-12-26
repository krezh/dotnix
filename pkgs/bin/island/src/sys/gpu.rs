#![forbid(unsafe_code)]

use super::stats::SysStats;
use super::{
    sensors::read_temp,
    sources::{push, read_text, read_u64},
};
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn discrete_gpu() -> Option<PathBuf> {
    fs::read_dir("/sys/class/drm")
        .ok()?
        .flatten()
        .map(|card| card.path().join("device"))
        .filter(|device| device.join("gpu_busy_percent").exists())
        .max_by_key(|device| read_u64(&device.join("mem_info_vram_total")).unwrap_or(0))
}

/// The bracketed marketing name in a pci.ids entry ("Navi 48 [Radeon RX 9070 XT]" → "Radeon RX 9070 XT"),
/// without a trailing memory size; a family list keeps its first member.
fn marketing(entry: &str) -> String {
    let name = entry.split(['[', ']']).nth(1).unwrap_or(entry);
    let name = name.split('/').next().unwrap_or(name).trim();
    match name.rsplit_once(' ') {
        Some((model, size))
            if size.ends_with("GB")
                && size[..size.len() - 2]
                    .chars()
                    .all(|char| char.is_ascii_digit()) =>
        {
            model.to_owned()
        }
        _ => name.to_owned(),
    }
}

/// Looks a device up in pci.ids text: the board under its subsystem entry if listed, else the chip.
/// Comment lines (`#`, unindented even inside a vendor's block) are skipped.
fn pci_name(database: &str, vendor: &str, product: &str, subsystem: &str) -> Option<String> {
    let (vendor, product, subsystem) = (
        format!("{vendor} "),
        format!("\t{product} "),
        format!("\t\t{subsystem} "),
    );
    let mut lines = database
        .lines()
        .filter(|line| !line.trim_start().starts_with('#') && !line.trim().is_empty())
        .skip_while(|line| !line.starts_with(&vendor))
        .skip(1)
        .take_while(|line| line.starts_with('\t'));
    let family = lines.find_map(|line| line.strip_prefix(&product))?;
    let board = lines
        .take_while(|line| line.starts_with("\t\t"))
        .find_map(|line| line.strip_prefix(&subsystem));
    Some(marketing(board.unwrap_or(family).trim()))
}

/// The card's name from the PCI database: the exact board from its subsystem entry
/// (e.g. "Radeon RX 9070 XT"), else the chip's family, else just the vendor.
pub(super) fn gpu_name(device: &Path) -> String {
    let id = |file: &str| {
        read_text(device.join(file))
            .trim_start_matches("0x")
            .to_lowercase()
    };
    let (vendor, product) = (id("vendor"), id("device"));
    let subsystem = format!("{} {}", id("subsystem_vendor"), id("subsystem_device"));
    let named = option_env!("ISLAND_PCI_IDS")
        .into_iter()
        .chain(["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"])
        .find_map(|path| fs::read_to_string(path).ok())
        .and_then(|database| pci_name(&database, &vendor, &product, &subsystem));
    named.unwrap_or_else(|| match vendor.as_str() {
        "1002" => "AMD GPU".to_owned(),
        "10de" => "NVIDIA GPU".to_owned(),
        "8086" => "Intel GPU".to_owned(),
        _ => "GPU".to_owned(),
    })
}

pub(super) fn instant(stats: &mut SysStats, device: Option<&Path>, hwmon: Option<&Path>) {
    let (Some(device), Some(gpu)) = (device, &mut stats.gpu) else {
        return;
    };
    gpu.vram_used = read_u64(&device.join("mem_info_vram_used")).unwrap_or(0);
    gpu.vram_total = read_u64(&device.join("mem_info_vram_total")).unwrap_or(0);
    gpu.fan_rpm = hwmon
        .and_then(|dir| read_u64(&dir.join("fan1_input")))
        .and_then(|rpm| u32::try_from(rpm).ok());
}

pub(super) fn sample(
    stats: &mut SysStats,
    device: Option<&Path>,
    hwmon: Option<&Path>,
    temperature: Option<&Path>,
    watched: bool,
) {
    if let (Some(device), Some(gpu)) = (device, &mut stats.gpu) {
        gpu.busy = read_u64(&device.join("gpu_busy_percent")).unwrap_or(0) as f32 / 100.0;
        gpu.temp = temperature.and_then(read_temp);
        gpu.power = stats
            .power
            .iter()
            .find(|source| source.label == "GPU")
            .map(|source| source.watts);
        push(&mut stats.gpu_history, gpu.busy);
        if let Some(temp) = gpu.temp {
            push(&mut stats.gpu_temp_history, temp);
        }
        if watched {
            instant(stats, Some(device), hwmon);
        }
    }
}

#[cfg(test)]
#[path = "gpu_test.rs"]
mod tests;
