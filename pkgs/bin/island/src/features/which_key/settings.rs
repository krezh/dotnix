use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Deserializer};

use crate::limits::{filled, read_as};

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Settings {
    pub(super) menus: BTreeMap<String, Vec<Entry>>,
}

/// One choice in a menu: the key that picks it, and either a command or a menu of its own.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    #[serde(deserialize_with = "key")]
    pub(super) key: String,
    #[serde(deserialize_with = "filled")]
    pub(super) desc: String,
    #[serde(default)]
    pub(super) cmd: Option<String>,
    #[serde(default)]
    pub(super) submenu: Vec<Entry>,
}

fn key<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    read_as(deserializer, |key| {
        let mut chars = key.chars();
        let one = chars
            .next()
            .is_some_and(|key| !key.is_whitespace() && !key.is_control());
        if one && chars.next().is_none() {
            Ok(key.to_owned())
        } else {
            Err(format!("key {key:?} must be one character"))
        }
    })
}

impl Settings {
    pub(super) fn check(&self) -> Result<(), String> {
        for (name, entries) in &self.menus {
            check_level(entries, name)?;
        }
        Ok(())
    }
}

fn check_level(entries: &[Entry], at: &str) -> Result<(), String> {
    if entries.is_empty() {
        return Err(format!("menu {at} has no entries"));
    }
    let mut keys = HashSet::new();
    for entry in entries {
        if !keys.insert(entry.key.as_str()) {
            return Err(format!("menu {at}: key {:?} is used twice", entry.key));
        }
        let command = entry
            .cmd
            .as_deref()
            .is_some_and(|cmd| !cmd.trim().is_empty());
        match (command, entry.submenu.is_empty()) {
            (true, true) => {}
            (false, false) => check_level(&entry.submenu, &format!("{at} › {}", entry.desc))?,
            (true, false) => {
                return Err(format!(
                    "menu {at}: key {:?} has both a cmd and a submenu",
                    entry.key
                ));
            }
            (false, true) => {
                return Err(format!(
                    "menu {at}: key {:?} needs a cmd or a submenu",
                    entry.key
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
