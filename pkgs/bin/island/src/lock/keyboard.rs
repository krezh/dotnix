//! Keys held down repeat, at the pace the compositor gives.

use std::time::{Duration, Instant};

use smithay_client_toolkit::seat::keyboard::{KeyEvent, Modifiers, RepeatInfo};

use crate::{
    gpu::{KEY_PACE, key_of, key_pace},
    key::Key,
};

/// Sent once however long they are held.
const ONCE: [&str; 2] = ["enter", "escape"];

struct Held {
    code: u32,
    key: Key,
    at: Instant,
}

pub struct Keyboard {
    pub modifiers: Modifiers,
    /// How long a key is held before it repeats, and how often then.
    pace: Option<(Duration, Duration)>,
    held: Option<Held>,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            modifiers: Modifiers::default(),
            pace: Some(KEY_PACE),
            held: None,
        }
    }
}

impl Keyboard {
    pub fn set_pace(&mut self, info: RepeatInfo) {
        self.pace = key_pace(info);
    }

    pub fn press(&mut self, event: &KeyEvent, now: Instant) -> Key {
        let key = key_of(event, &self.modifiers);
        self.held = self
            .pace
            .filter(|_| !key.name.is_empty() && !ONCE.contains(&key.name.as_str()))
            .map(|(after, _)| Held {
                code: event.raw_code,
                key: key.clone(),
                at: now + after,
            });
        key
    }

    pub fn release(&mut self, event: &KeyEvent) {
        self.held.take_if(|held| held.code == event.raw_code);
    }

    pub fn let_go(&mut self) {
        self.held = None;
    }

    /// The key to press again now, if one is due.
    pub fn repeat(&mut self, now: Instant) -> Option<Key> {
        let (_, every) = self.pace?;
        let held = self.held.as_mut().filter(|held| held.at <= now)?;
        held.at = now + every;
        Some(held.key.clone())
    }

    pub fn next(&self) -> Option<Instant> {
        self.held.as_ref().map(|held| held.at)
    }
}
