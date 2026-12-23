//! A feature's settings as they are now, shared with its workers, so reading the config again
//! changes them in place and a worker that restarts starts with the latest.

use std::sync::{Arc, Mutex};

use serde::de::DeserializeOwned;

use super::parse_settings;
use crate::sync::lock;

pub struct Current<T>(Arc<Mutex<Arc<T>>>);

impl<T> Clone for Current<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Current<T> {
    pub fn new(settings: T) -> Self {
        Self(Arc::new(Mutex::new(Arc::new(settings))))
    }

    pub fn get(&self) -> Arc<T> {
        lock(&self.0).clone()
    }
}

impl<T: DeserializeOwned + Default> Current<T> {
    /// Takes the section as it is now, checked before; the defaults once it is gone.
    pub fn set(&self, section: Option<&toml::Value>) {
        let settings = Arc::new(settings_of(section));
        *lock(&self.0) = settings;
    }
}

/// What a checked section says, or the defaults without one.
pub fn settings_of<T: DeserializeOwned + Default>(section: Option<&toml::Value>) -> T {
    section
        .and_then(|section| parse_settings(section).ok())
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "current_test.rs"]
mod tests;
