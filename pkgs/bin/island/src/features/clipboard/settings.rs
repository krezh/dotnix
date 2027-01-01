use serde::{Deserialize, Deserializer};

use super::paste::Shortcut;
use crate::limits::{at_least, read_as};

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
#[derive(Default)]
pub(super) struct Settings {
    pub(super) history: History,
    /// Restore the newest entry when the clipboard empties. Off unless asked for: an app quitting
    /// and a password manager clearing a secret it copied look the same, and only the hint some
    /// password managers add keeps a secret out of the history.
    pub(super) persist: bool,
    pub(super) paste: Paste,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct History {
    #[serde(deserialize_with = "at_least::<1, _, _>")]
    pub(super) max_entries: usize,
    #[serde(deserialize_with = "at_least::<1, _, _>")]
    pub(super) max_total_mb: u64,
    #[serde(deserialize_with = "at_least::<1, _, _>")]
    pub(super) max_item_mb: u64,
    pub(super) images: bool,
}

impl Default for History {
    fn default() -> Self {
        Self {
            max_entries: 200,
            max_total_mb: 256,
            max_item_mb: 32,
            images: true,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Paste {
    /// Empty only puts a picked entry on the clipboard.
    #[serde(deserialize_with = "shortcut")]
    pub(super) keys: Option<Shortcut>,
    #[serde(deserialize_with = "shortcut")]
    pub(super) terminal_keys: Option<Shortcut>,
    /// Window classes.
    pub(super) terminals: Vec<String>,
}

fn shortcut<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Shortcut>, D::Error> {
    read_as(deserializer, Shortcut::parse)
}

impl Default for Paste {
    fn default() -> Self {
        Self {
            keys: Shortcut::parse("ctrl+v").ok().flatten(),
            terminal_keys: Shortcut::parse("ctrl+shift+v").ok().flatten(),
            terminals: [
                "com.mitchellh.ghostty",
                "dev.rockorager.monstar",
                "kitty",
                "foot",
                "footclient",
                "Alacritty",
                "org.wezfurlong.wezterm",
                "org.gnome.Ptyxis",
                "org.gnome.Console",
                "org.kde.konsole",
                "xterm",
            ]
            .map(str::to_owned)
            .to_vec(),
        }
    }
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
