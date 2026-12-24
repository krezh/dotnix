//! Reading the config again while island runs: where it comes from, and what of a new one differs
//! from the one in use.

use std::{collections::BTreeSet, path::PathBuf};

use crate::config::{self, Config};

/// Where the config comes from, and what the flags and the environment say over it.
#[derive(Clone, Debug, Default)]
pub struct Source {
    pub path: Option<PathBuf>,
    pub radius: Option<f32>,
    pub power: Option<f32>,
    pub opacity: Option<f32>,
    pub icon_theme: Option<String>,
    /// `ISLAND_LOG` says what is logged.
    pub logs_from_env: bool,
}

impl Source {
    /// The config as it is now, with the flags over it.
    pub fn load(&self) -> Result<Config, String> {
        let mut config = config::load(self.path.clone())?;
        let appearance = &mut config.appearance;
        appearance.radius = self.radius.unwrap_or(appearance.radius);
        appearance.power = self.power.unwrap_or(appearance.power);
        appearance.opacity = self.opacity.unwrap_or(appearance.opacity);
        if let Some(theme) = &self.icon_theme {
            appearance.icon_theme.clone_from(theme);
        }
        Ok(config)
    }
}

/// The config a running island uses, and where it came from.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub source: Source,
    pub config: Config,
}

impl Loaded {
    /// The level to log at from now on, if `config` changes it. One set with `island ctl log`
    /// stays until then.
    pub fn new_log_level<'a>(&self, config: &'a Config) -> Option<&'a str> {
        (!self.source.logs_from_env && config.log != self.config.log)
            .then_some(config.log.level.as_str())
    }

    /// The features whose settings `config` changes, adds or takes out.
    pub fn changed_features(&self, config: &Config) -> Vec<String> {
        let (old, new) = (&self.config.features.settings, &config.features.settings);
        let names: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
        names
            .into_iter()
            .filter(|name| old.get(*name) != new.get(*name))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
#[path = "reload_test.rs"]
mod tests;
