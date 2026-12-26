#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

pub(super) const HISTORY: usize = 40;

pub(super) fn read_text(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

pub fn read_u64(path: &Path) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// How long since the machine booted.
pub fn uptime() -> Option<Duration> {
    let seconds: f64 = fs::read_to_string("/proc/uptime")
        .ok()?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    Duration::try_from_secs_f64(seconds).ok()
}

pub(super) fn os_name() -> String {
    fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|release| {
            let field = |key: &str| {
                release.lines().find_map(|line| {
                    line.strip_prefix(key)
                        .map(|value| value.trim_matches('"').to_owned())
                })
            };
            match (field("NAME="), field("VERSION_ID=")) {
                (Some(name), Some(version)) => Some(format!("{name} {version}")),
                _ => field("PRETTY_NAME="),
            }
        })
        .unwrap_or_else(|| "Linux".to_owned())
}

pub(super) fn generation() -> Option<u32> {
    let link = fs::read_link("/nix/var/nix/profiles/system").ok()?;
    link.file_name()?
        .to_str()?
        .strip_prefix("system-")?
        .strip_suffix("-link")?
        .parse()
        .ok()
}

pub(super) fn push(history: &mut Vec<f32>, value: f32) {
    if history.len() == HISTORY {
        history.remove(0);
    }
    history.push(value);
}

pub(super) fn rate(
    now: (u64, u64, Instant),
    prev: Option<(u64, u64, Instant)>,
) -> Option<(f64, f64)> {
    let (prev_a, prev_b, at) = prev?;
    let seconds = now.2.duration_since(at).as_secs_f64();
    (seconds > 0.0).then(|| {
        (
            now.0.saturating_sub(prev_a) as f64 / seconds,
            now.1.saturating_sub(prev_b) as f64 / seconds,
        )
    })
}
