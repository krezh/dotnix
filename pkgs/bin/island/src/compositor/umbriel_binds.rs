//! umbriel's keybinds, named and grouped by its own catalog of actions, the one `umbriel msg --help`
//! and its cheatsheet use.

use std::{
    collections::HashMap,
    process::{Command, Stdio},
    sync::OnceLock,
    thread,
};

use serde_json::Value;

use super::umbriel_ipc;
use crate::wm::{Held, Keybind};

/// What umbriel says an action does, and the group it lists it under.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Catalog(HashMap<String, (String, String)>);

static CATALOG: OnceLock<Catalog> = OnceLock::new();

pub fn keybinds() -> Result<Vec<Keybind>, String> {
    let value = umbriel_ipc::config("keybinds")
        .map_err(|error| format!("cannot read umbriel's keybinds: {error}"))?;
    Ok(parse(&value, catalog()))
}

fn catalog() -> &'static Catalog {
    CATALOG.get_or_init(|| {
        Command::new("umbriel")
            .args(["msg", "--help"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map(|output| catalog_of(&String::from_utf8_lossy(&output.stdout)))
            .unwrap_or_default()
    })
}

/// An action that starts a command, and that command.
fn spawned(action: &str) -> Option<(&str, &str)> {
    let verb = action.split_whitespace().next()?;
    matches!(verb, "spawn" | "spawn-floating").then(|| (verb, action[verb.len()..].trim()))
}

/// Reads the actions out of `umbriel msg --help`: a group's name on a line of its own, then its
/// actions indented, each its usage then, past a wider gap, what it does.
pub(super) fn catalog_of(help: &str) -> Catalog {
    let mut catalog = HashMap::new();
    let mut group = None;
    let mut listing = false;
    for line in help.lines() {
        if line.starts_with("Available actions") {
            listing = true;
            continue;
        }
        if !listing || line.trim().is_empty() {
            continue;
        }
        if !line.starts_with(' ') {
            group = Some(line.trim().to_owned());
            continue;
        }
        let Some(group) = &group else { continue };
        let line = line.trim();
        let Some((usage, about)) = line.split_once("  ") else {
            continue;
        };
        let Some(action) = usage.split_whitespace().next() else {
            continue;
        };
        catalog.insert(action.to_owned(), (group.clone(), about.trim().to_owned()));
    }
    Catalog(catalog)
}

pub(super) fn parse(value: &Value, catalog: &Catalog) -> Vec<Keybind> {
    let Value::Object(binds) = value else {
        return Vec::new();
    };
    binds
        .iter()
        .filter_map(|(chord, bind)| keybind(chord, bind, catalog))
        .collect()
}

fn keybind(chord: &str, bind: &Value, catalog: &Catalog) -> Option<Keybind> {
    let (action, repeats, locked, submap) = match bind {
        Value::String(action) => (action.clone(), true, false, None),
        Value::Object(fields) => {
            let action = fields
                .get("action")
                .or_else(|| fields.get("release"))
                .and_then(Value::as_str)?
                .to_owned();
            let flag = |name: &str, default: bool| {
                fields.get(name).and_then(Value::as_bool).unwrap_or(default)
            };
            let submap = fields
                .get("submap")
                .and_then(Value::as_str)
                .filter(|submap| !submap.is_empty())
                .map(str::to_owned);
            (
                action,
                flag("repeat", true),
                flag("allow_when_locked", false),
                submap,
            )
        }
        _ => return None,
    };
    let (held, key) = chord_of(chord)?;
    let verb = action.split_whitespace().next().unwrap_or_default();
    let command = spawned(&action)
        .map(|(_, command)| command.to_owned())
        .filter(|command| !command.is_empty());
    let known = catalog.0.get(verb);
    Some(Keybind {
        held,
        key,
        submap,
        name: None,
        about: known.map(|(_, about)| about.clone()),
        group: known.map(|(group, _)| group.clone()),
        run: action.clone(),
        action,
        command,
        locked,
        repeats,
    })
}

/// `Mod+Shift+Return` as what is held and the key.
pub(super) fn chord_of(chord: &str) -> Option<(Vec<Held>, String)> {
    let mut parts: Vec<&str> = chord.split('+').map(str::trim).collect();
    let key = parts.pop().filter(|key| !key.is_empty())?.to_owned();
    let mut held: Vec<Held> = parts
        .into_iter()
        .filter_map(|part| match part.to_ascii_lowercase().as_str() {
            "mod" | "super" | "logo" | "meta" | "win" => Some(Held::Super),
            "ctrl" | "control" => Some(Held::Ctrl),
            "alt" => Some(Held::Alt),
            "shift" => Some(Held::Shift),
            _ => None,
        })
        .collect();
    held.sort();
    held.dedup();
    Some((held, key))
}

/// `umbriel msg` takes the action as it is written in the config, a spawn's command as one word.
pub(super) fn words(action: &str) -> Vec<String> {
    if let Some((verb, command)) = spawned(action) {
        return vec![verb.to_owned(), command.to_owned()];
    }
    action.split_whitespace().map(str::to_owned).collect()
}

pub fn run(action: &str) -> Result<(), String> {
    let mut child = Command::new("umbriel")
        .arg("msg")
        .args(words(action))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("cannot run umbriel msg: {error}"))?;
    thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
#[path = "umbriel_binds_test.rs"]
mod tests;
