#![forbid(unsafe_code)]

use super::sources::{read_text, read_u64};
use std::fs;
use std::path::{Path, PathBuf};

pub(super) struct Probe {
    pub(super) label: String,
    pub(super) path: PathBuf,
    pub(super) rank: u32,
}

pub(super) fn read_temp(path: &Path) -> Option<f32> {
    read_u64(path).map(|millidegrees| millidegrees as f32 / 1000.0)
}

pub(super) fn first_dir(dir: &Path) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .next()
}

pub(super) fn temp_input(dir: &Path, label: &str) -> Option<PathBuf> {
    (1..=16).find_map(|index| {
        let found = fs::read_to_string(dir.join(format!("temp{index}_label")))
            .is_ok_and(|text| text.trim() == label);
        found.then(|| dir.join(format!("temp{index}_input")))
    })
}

pub(super) fn hwmon_temp(name: &str, label: &str) -> Option<PathBuf> {
    fs::read_dir("/sys/class/hwmon")
        .ok()?
        .flatten()
        .find_map(|hwmon| {
            let dir = hwmon.path();
            fs::read_to_string(dir.join("name"))
                .is_ok_and(|text| text.trim() == name)
                .then(|| temp_input(&dir, label))?
        })
}

pub(super) fn hwmons() -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = fs::read_dir("/sys/class/hwmon")
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .map(|dir| (read_text(dir.join("name")), dir))
        .collect();
    found.sort_by(|a, b| a.1.cmp(&b.1));
    found
}

pub(super) fn is_hwmon(dir: &Path, canonical: Option<&Path>) -> bool {
    canonical.is_some_and(|wanted| dir.canonicalize().ok().as_deref() == Some(wanted))
}

/// Every temperature worth showing, named for people rather than drivers, in a stable order.
pub(super) fn sensors(gpu_hwmon: Option<&Path>) -> Vec<Probe> {
    let mut probes = Vec::new();
    let (mut nvme, mut ram) = (0, 0);
    let gpu_hwmon = gpu_hwmon.and_then(|dir| dir.canonicalize().ok());
    for (name, dir) in hwmons() {
        let discrete = is_hwmon(&dir, gpu_hwmon.as_deref());
        let mut add = |label: String, input: Option<PathBuf>, rank: u32| {
            if let Some(path) = input.filter(|path| path.exists()) {
                probes.push(Probe { label, path, rank });
            }
        };
        match name.as_str() {
            "k10temp" => {
                add("CPU".into(), temp_input(&dir, "Tctl"), 0);
                for ccd in 1..=8 {
                    add(
                        format!("CCD {ccd}"),
                        temp_input(&dir, &format!("Tccd{ccd}")),
                        ccd,
                    );
                }
            }
            "coretemp" => add("CPU".into(), temp_input(&dir, "Package id 0"), 0),
            "amdgpu" if discrete => {
                add("GPU".into(), temp_input(&dir, "edge"), 20);
                add("Hotspot".into(), temp_input(&dir, "junction"), 21);
                add("GPU mem".into(), temp_input(&dir, "mem"), 22);
            }
            "amdgpu" => add(
                "iGPU".into(),
                temp_input(&dir, "edge").or_else(|| Some(dir.join("temp1_input"))),
                23,
            ),
            "nvme" => {
                nvme += 1;
                add(
                    format!("NVMe {nvme}"),
                    temp_input(&dir, "Composite").or_else(|| Some(dir.join("temp1_input"))),
                    30 + nvme,
                );
            }
            "spd5118" | "jc42" => {
                ram += 1;
                add(
                    format!("RAM {ram}"),
                    Some(dir.join("temp1_input")),
                    50 + ram,
                );
            }
            name if name.contains("prom") => {
                add("Chipset".into(), Some(dir.join("temp1_input")), 70)
            }
            name if name.starts_with("iwlwifi")
                || name.starts_with("mt79")
                || name.starts_with("ath") =>
            {
                add("Wi-Fi".into(), Some(dir.join("temp1_input")), 80);
            }
            name if ["r8169", "igc", "e1000", "atlantic", "ixgbe", "bnxt"]
                .iter()
                .any(|nic| name.starts_with(nic)) =>
            {
                add("Network".into(), Some(dir.join("temp1_input")), 79);
            }
            _ => {}
        }
    }
    probes.sort_by_key(|probe| probe.rank);
    probes
}
