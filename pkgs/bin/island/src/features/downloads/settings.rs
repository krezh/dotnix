use std::path::PathBuf;

use serde::Deserialize;

use crate::paths;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// aria2-next, which does the downloading; empty leaves downloads off.
    pub command: String,
    /// Where files go; `~/Downloads` without one.
    pub directory: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            command: "aria2-next".to_owned(),
            directory: None,
        }
    }
}

impl Settings {
    pub fn is_enabled(&self) -> bool {
        !self.command.is_empty()
    }

    pub fn check(&self) -> Result<(), String> {
        match &self.directory {
            Some(directory) if !directory.is_absolute() => {
                Err("directory must start with /".to_owned())
            }
            _ => Ok(()),
        }
    }

    pub fn directory(&self) -> Option<PathBuf> {
        self.directory
            .clone()
            .or_else(|| paths::home().map(|home| home.join("Downloads")))
    }
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
