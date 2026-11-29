//! `[features.tray]`: apps never shown.

use serde::Deserialize;

use crate::features::parse_settings;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// By SNI Id or title.
    pub hidden: Vec<String>,
}

impl Settings {
    pub fn hides(&self, id: &str, title: &str) -> bool {
        self.hidden
            .iter()
            .any(|name| name.eq_ignore_ascii_case(id) || name.eq_ignore_ascii_case(title))
    }
}

pub fn check(settings: &toml::Value) -> Result<(), String> {
    parse_settings::<Settings>(settings).map(|_| ())
}
