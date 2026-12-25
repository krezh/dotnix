use std::time::Duration;

use serde::Deserialize;

use super::chime::Sound;
use crate::features::parse_settings;

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Settings {
    pub(super) privacy: Privacy,
    pub(super) history_days: u32,
    /// How long a pop-up shows when its app does not say.
    pub(super) timeout_seconds: u32,
    pub(super) chime: Chime,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            privacy: Privacy::default(),
            history_days: 7,
            timeout_seconds: 5,
            chime: Chime::default(),
        }
    }
}

impl Settings {
    pub(super) fn timeout(&self) -> Duration {
        Duration::from_secs(self.timeout_seconds.into())
    }
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Privacy {
    pub(super) private: bool,
    pub(super) private_apps: Vec<String>,
    pub(super) hide_on_lock: bool,
}

impl Default for Privacy {
    fn default() -> Self {
        Self {
            private: false,
            private_apps: Vec::new(),
            hide_on_lock: true,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Chime {
    pub(super) sound: Sound,
    /// Percent.
    pub(super) volume: u8,
}

impl Default for Chime {
    fn default() -> Self {
        Self {
            sound: Sound::default(),
            volume: 100,
        }
    }
}

pub(super) fn check(settings: &toml::Value) -> Result<(), String> {
    let settings = parse_settings::<Settings>(settings)?;
    if settings.timeout_seconds == 0 {
        return Err("timeout_seconds must be at least 1".to_owned());
    }
    if settings.chime.volume > 100 {
        return Err("chime.volume must be 0 to 100".to_owned());
    }
    Ok(())
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
