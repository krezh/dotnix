//! Desktop entries, as apps describe themselves: where they are, and the keys of their
//! `[Desktop Entry]` group.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use crate::paths;

const DEEPEST: usize = 3;

/// Where desktop entries are, the first winning.
pub fn dirs() -> Vec<PathBuf> {
    paths::data_dirs()
        .into_iter()
        .map(|dir| dir.join("applications"))
        .collect()
}

/// Every entry in `dirs` by its file's name, such as `org.gnome.Nautilus.desktop`, or in a
/// subfolder by `folder-name.desktop`: in the order of
/// `dirs` and by name within each, the first of a name winning.
pub fn files(dirs: &[PathBuf]) -> Vec<(String, PathBuf)> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for dir in dirs {
        for (id, path) in within(dir, "", DEEPEST) {
            if seen.insert(id.clone()) {
                found.push((id, path));
            }
        }
    }
    found
}

pub fn folders(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut level = dirs.to_vec();
    for _ in 0..DEEPEST {
        let next = level
            .iter()
            .filter_map(|dir| fs::read_dir(dir).ok())
            .flat_map(|entries| entries.flatten().map(|entry| entry.path()))
            .filter(|path| {
                path.extension()
                    .is_none_or(|extension| extension != "desktop")
                    && path.is_dir()
            })
            .collect();
        found.append(&mut level);
        level = next;
    }
    found.append(&mut level);
    found
}

fn within(dir: &Path, prefix: &str, deeper: usize) -> Vec<(String, PathBuf)> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    paths.sort();
    let mut found = Vec::new();
    for path in paths {
        let Some(name) = path.file_name() else {
            continue;
        };
        let id = format!("{prefix}{}", name.to_string_lossy());
        if path
            .extension()
            .is_some_and(|extension| extension == "desktop")
        {
            found.push((id, path));
        } else if deeper > 0 && path.is_dir() {
            found.extend(within(&path, &format!("{id}-"), deeper - 1));
        }
    }
    found
}

pub fn unescaped(value: &str) -> String {
    let mut plain = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(char) = chars.next() {
        if char != '\\' {
            plain.push(char);
            continue;
        }
        match chars.next() {
            Some('s') => plain.push(' '),
            Some('n') => plain.push('\n'),
            Some('t') => plain.push('\t'),
            Some('r') => plain.push('\r'),
            Some('\\') => plain.push('\\'),
            Some(other) => plain.extend(['\\', other]),
            None => plain.push('\\'),
        }
    }
    plain
}

pub fn shown_in(current: &str, only: Option<&str>, not: Option<&str>) -> bool {
    let named = |list: &str| {
        list.split(';')
            .any(|name| !name.is_empty() && current.split(':').any(|desktop| desktop == name))
    };
    only.is_none_or(named) && !not.is_some_and(named)
}

/// The keys of the `[Desktop Entry]` group and their values, trimmed; other groups, such as
/// actions, are left out.
pub fn keys(raw: &str) -> Vec<(&str, &str)> {
    let mut in_entry = false;
    let mut keys = Vec::new();
    for line in raw.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if let Some((key, value)) = line.split_once('=').filter(|_| in_entry) {
            keys.push((key.trim(), value.trim()));
        }
    }
    keys
}

#[cfg(test)]
#[path = "desktop_test.rs"]
mod tests;
