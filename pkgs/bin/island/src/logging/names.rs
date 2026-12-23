use crate::cli::{LEVELS, Line, Mistake, Tone};

use super::{entry::module, filter::CRATE};

pub const OWN: &[&str] = &[
    "activation",
    "before_sleep",
    "capture",
    "compositor",
    "copy",
    "db",
    "dbus",
    "frames",
    "gpu",
    "greet",
    CRATE,
    "keyring",
    "launch",
    "lock",
    "logging",
    "online",
    "output",
    "panic",
    "portrait",
    "resume",
    "screensaver",
    "session_lock",
    "share",
    "supervisor",
    "sys",
];

const LOCKED: &str = include_str!("../../Cargo.lock");

pub fn all() -> Vec<&'static str> {
    let mut names: Vec<&str> = crate::features::NAMES.iter().chain(OWN).copied().collect();
    names.sort_unstable();
    names.dedup();
    names
}

fn is_dependency(name: &str) -> bool {
    LOCKED
        .lines()
        .filter_map(|line| line.strip_prefix("name = \"")?.strip_suffix('"'))
        .any(|package| package.replace('-', "_") == name)
}

pub fn check(name: &str) -> Result<(), Mistake> {
    let path = module(name);
    let first = path.split("::").next().unwrap_or(path);
    if all().contains(&first) || is_dependency(first) {
        return Ok(());
    }
    Err(
        Mistake::new(Line::new().plain("No module ").push(Tone::Strong, name))
            .did_you_mean(name, all().into_iter().chain(LEVELS.iter().copied()))
            .see_help("island logs"),
    )
}

#[cfg(test)]
#[path = "names_test.rs"]
mod tests;
