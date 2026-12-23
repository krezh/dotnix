//! The conversations the backends have saved for the chat, on disk so the next island forgets
//! what this one leaves behind.

use std::{fs, path::PathBuf};

use super::converse::Backend;

#[derive(Default)]
pub struct Kept {
    path: Option<PathBuf>,
    sessions: Vec<(Backend, String)>,
}

impl Kept {
    pub fn open(path: Option<PathBuf>) -> Self {
        let sessions = path
            .as_ref()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        Self { path, sessions }
    }

    pub fn add(&mut self, backend: Backend, session: &str) {
        if !self.sessions.iter().any(|(_, known)| known == session) {
            self.sessions.push((backend, session.to_owned()));
            self.save();
        }
    }

    pub fn remove(&mut self, session: &str) {
        self.sessions.retain(|(_, known)| known != session);
        self.save();
    }

    pub fn take(&mut self) -> Vec<(Backend, String)> {
        let sessions = std::mem::take(&mut self.sessions);
        if !sessions.is_empty() {
            self.save();
        }
        sessions
    }

    fn save(&self) {
        let Some(path) = &self.path else {
            return;
        };
        if self.sessions.is_empty() {
            let _ = fs::remove_file(path);
            return;
        }
        if let Some(folder) = path.parent() {
            let _ = fs::create_dir_all(folder);
        }
        if let Ok(raw) = serde_json::to_string(&self.sessions) {
            let _ = fs::write(path, raw);
        }
    }
}

#[cfg(test)]
#[path = "kept_test.rs"]
mod tests;
