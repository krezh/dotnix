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
    "feed",
    "frames",
    "gpu",
    "greet",
    "instance",
    CRATE,
    "keyring",
    "launch",
    "lock",
    "logging",
    "online",
    "output",
    "panic",
    "portrait",
    "priority",
    "registry",
    "resume",
    "running",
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

fn valid_segment(segment: &str) -> bool {
    let mut chars = segment.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn known(name: &str) -> bool {
    all()
        .into_iter()
        .any(|known| known.replace('-', "_") == name)
        || is_dependency(name)
}

pub fn check(name: &str) -> Result<(), Mistake> {
    let path = module(name);
    let mut segments = path.split("::");
    let first = segments.next().unwrap_or("");
    let canonical = first.replace('-', "_");
    if valid_segment(&canonical) && segments.all(valid_segment) && known(&canonical) {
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
