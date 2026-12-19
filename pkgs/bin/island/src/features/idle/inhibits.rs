//! The apps that asked for the screen to stay awake, kept in a file so that a restarted island still
//! knows of them: an app asks once, and never again.

use std::{fs, path::Path};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub cookie: u32,
    /// The asking connection's unique bus name, which no other connection is ever given.
    pub owner: String,
    pub app: String,
    pub reason: String,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inhibits {
    last: u32,
    held: Vec<Held>,
}

impl Inhibits {
    pub fn held(&self) -> &[Held] {
        &self.held
    }

    /// The cookie the app hands back to let go; never 0, which apps take for a failure.
    pub fn add(&mut self, owner: &str, app: &str, reason: &str) -> u32 {
        loop {
            self.last = self.last.wrapping_add(1);
            let cookie = self.last;
            if cookie != 0 && self.held.iter().all(|held| held.cookie != cookie) {
                self.held.push(Held {
                    cookie,
                    owner: owner.to_owned(),
                    app: app.to_owned(),
                    reason: reason.to_owned(),
                });
                return cookie;
            }
        }
    }

    /// Whether it was held.
    pub fn remove(&mut self, cookie: u32) -> bool {
        let before = self.held.len();
        self.held.retain(|held| held.cookie != cookie);
        self.held.len() != before
    }

    /// Lets go of all an app asked for, as it leaves the bus; whether it held any.
    pub fn forget(&mut self, owner: &str) -> bool {
        self.keep(|held| held != owner)
    }

    /// Keeps those whose app is still there; whether any went.
    pub fn keep(&mut self, there: impl Fn(&str) -> bool) -> bool {
        let before = self.held.len();
        self.held.retain(|held| there(&held.owner));
        self.held.len() != before
    }

    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string(self).map_err(std::io::Error::other)?;
        let partial = path.with_extension("partial");
        fs::write(&partial, text)?;
        fs::rename(partial, path)
    }
}

#[cfg(test)]
#[path = "inhibits_test.rs"]
mod tests;
