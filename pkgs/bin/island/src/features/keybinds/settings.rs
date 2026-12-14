use serde::Deserialize;

use crate::features::parse_settings;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum View {
    /// A list beside a preview of the selected keybind.
    #[default]
    List,
    /// Every group at once, as cards in columns.
    Cheatsheet,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Settings {
    /// The view it opens on until the other is picked.
    pub(super) view: View,
}

pub(super) fn check(settings: &toml::Value) -> Result<(), String> {
    parse_settings::<Settings>(settings).map(drop)
}
