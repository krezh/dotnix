#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// A program name without Nix wrapper decoration: `.zen-twilight-wrapped` and the kernel's
/// 15-byte `.Hyprland-wrapp` both become their plain names.
fn program_name(raw: &str) -> String {
    let name = raw.strip_prefix('.').unwrap_or(raw);
    let name = match name.rfind("-wrap") {
        Some(at) if raw.starts_with('.') || name[at..] == *"-wrapped" => &name[..at],
        _ => name,
    };
    name.to_owned()
}

/// Which program a process belongs to: its executable, so a browser's content processes
/// ("Isolated Web Co", "Web Content") count as the browser; the short name when that is unreadable.
pub(super) fn program(pid_dir: &Path, comm: &str) -> String {
    fs::read_link(pid_dir.join("exe"))
        .ok()
        .and_then(|exe| {
            exe.file_name().map(|name| {
                name.to_string_lossy()
                    .trim_end_matches(" (deleted)")
                    .to_owned()
            })
        })
        .map_or_else(|| program_name(comm), |exe| program_name(&exe))
}

/// CPU ticks per process, labelled by program, so a browser's many processes count as one.
/// `programs` keeps the names of the processes still running.
pub(super) fn process_ticks(
    programs: &mut HashMap<(u32, u64), String>,
) -> (HashMap<u32, (String, u64)>, usize) {
    let mut ticks = HashMap::new();
    let mut known = HashMap::with_capacity(programs.len());
    let mut count = 0;
    for entry in fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        let Ok(stat) = fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        count += 1;
        let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else {
            continue;
        };
        let fields: Vec<&str> = stat[close + 1..].split_whitespace().collect();
        let field = |index: usize| {
            fields
                .get(index)
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0)
        };
        let started = field(19);
        let name = match programs.remove(&(pid, started)) {
            Some(name) => name,
            None => program(&entry.path(), &stat[open + 1..close]),
        };
        known.insert((pid, started), name.clone());
        ticks.insert(pid, (name, field(11) + field(12)));
    }
    *programs = known;
    (ticks, count)
}

#[cfg(test)]
#[path = "processes_test.rs"]
mod tests;
