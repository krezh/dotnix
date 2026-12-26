#![forbid(unsafe_code)]

use super::sensors::{Probe, hwmons, is_hwmon};
use super::sources::{HISTORY, push, read_u64};
use super::stats::PowerSource;
use std::path::Path;

/// Power draw in watts from GPU sensors: the discrete card first, then any integrated one.
pub(super) fn power_sources(gpu_hwmon: Option<&Path>) -> Vec<Probe> {
    let gpu_hwmon = gpu_hwmon.and_then(|dir| dir.canonicalize().ok());
    let mut sources: Vec<Probe> = hwmons()
        .into_iter()
        .filter(|(name, _)| name == "amdgpu")
        .filter_map(|(_, dir)| {
            let discrete = is_hwmon(&dir, gpu_hwmon.as_deref());
            let path = ["power1_average", "power1_input"]
                .into_iter()
                .map(|file| dir.join(file))
                .find(|path| path.exists())?;
            Some(Probe {
                label: if discrete {
                    "GPU".into()
                } else {
                    "iGPU".into()
                },
                path,
                rank: u32::from(!discrete),
            })
        })
        .collect();
    sources.sort_by_key(|probe| probe.rank);
    sources
}

/// A source for each power probe, keeping the history of one already known.
pub(super) fn power_stats(probes: &[Probe], known: &mut Vec<PowerSource>) -> Vec<PowerSource> {
    probes
        .iter()
        .map(|probe| {
            known
                .iter()
                .position(|source| source.label == probe.label)
                .map(|index| known.swap_remove(index))
                .unwrap_or_else(|| PowerSource {
                    label: probe.label.clone(),
                    watts: 0.0,
                    history: Vec::with_capacity(HISTORY),
                })
        })
        .collect()
}

pub(super) fn sample(probes: &[Probe], sources: &mut [PowerSource]) {
    for (probe, source) in probes.iter().zip(sources) {
        if let Some(microwatts) = read_u64(&probe.path) {
            let watts = microwatts as f32 / 1_000_000.0;
            source.watts = watts;
            push(&mut source.history, watts);
        }
    }
}
