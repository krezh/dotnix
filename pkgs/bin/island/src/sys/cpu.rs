#![forbid(unsafe_code)]

use super::stats::SysStats;
use super::{
    sensors::read_temp,
    sources::{push, read_u64},
};
use std::fs;

/// Idle and total jiffies from one `cpu` line of `/proc/stat`.
fn parse_cpu_line(line: &str) -> Option<(u64, u64)> {
    let mut fields = line
        .split_whitespace()
        .skip(1)
        .take(8)
        .filter_map(|field| field.parse::<u64>().ok());
    let user = fields.next()?;
    let nice = fields.next()?;
    let system = fields.next()?;
    let idle = fields.next()?;
    let iowait = fields.next()?;
    let rest: u64 = fields.sum();
    Some((idle + iowait, user + nice + system + idle + iowait + rest))
}

fn busy((idle, total): (u64, u64), (prev_idle, prev_total): (u64, u64)) -> Option<f32> {
    let d_total = total.saturating_sub(prev_total);
    (d_total > 0).then(|| 1.0 - idle.saturating_sub(prev_idle) as f32 / d_total as f32)
}

pub(super) fn cpu_ghz() -> Option<f32> {
    let khz: Vec<u64> = fs::read_dir("/sys/devices/system/cpu")
        .ok()?
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .and_then(|name| name.strip_prefix("cpu"))
                .is_some_and(|rest| {
                    rest.chars().all(|char| char.is_ascii_digit()) && !rest.is_empty()
                })
        })
        .filter_map(|entry| read_u64(&entry.path().join("cpufreq/scaling_cur_freq")))
        .collect();
    (!khz.is_empty()).then(|| khz.iter().sum::<u64>() as f32 / khz.len() as f32 / 1_000_000.0)
}

pub(super) fn cpu_model() -> String {
    fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|info| {
            info.lines()
                .find_map(|line| line.strip_prefix("model name"))
                .and_then(|rest| rest.split_once(':'))
                .map(|(_, model)| {
                    model
                        .split_whitespace()
                        .filter(|word| {
                            !word.ends_with("-Core") && *word != "Processor" && *word != "AMD"
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                })
        })
        .unwrap_or_default()
}

pub(super) fn update_cores<'a>(
    stats: &mut SysStats,
    previous: &mut Vec<(u64, u64)>,
    lines: impl Iterator<Item = &'a str>,
) {
    let cores: Vec<(u64, u64)> = lines
        .take_while(|line| line.starts_with("cpu"))
        .filter_map(parse_cpu_line)
        .collect();
    stats.cores.clear();
    stats.cores.extend(
        cores
            .iter()
            .zip(previous.iter().copied().chain(std::iter::repeat((0, 0))))
            .map(|(core, prev)| {
                if prev.1 == 0 {
                    0.0
                } else {
                    busy(*core, prev).unwrap_or(0.0)
                }
            }),
    );
    *previous = cores;
}

pub(super) fn sample(
    stats: &mut SysStats,
    previous: &mut Option<(u64, u64)>,
    cores: &mut Vec<(u64, u64)>,
    temperature: Option<&std::path::Path>,
    watched: bool,
) {
    if let Ok(stat) = fs::read_to_string("/proc/stat") {
        let mut lines = stat.lines();
        if let Some(total) = lines.next().and_then(parse_cpu_line) {
            if let Some(cpu) = previous.and_then(|prev| busy(total, prev)) {
                stats.cpu = cpu;
                push(&mut stats.cpu_history, cpu);
            }
            *previous = Some(total);
        }
        if watched {
            update_cores(stats, cores, lines);
        }
    }
    stats.cpu_temp = temperature.and_then(read_temp);
    if let Some(temp) = stats.cpu_temp {
        push(&mut stats.cpu_temp_history, temp);
    }
}
