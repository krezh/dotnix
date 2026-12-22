//! Keys held down repeat, at the pace the compositor gives.

#![forbid(unsafe_code)]

use std::{
    fmt,
    time::{Duration, Instant},
};

use smithay_client_toolkit::seat::keyboard::{KeyEvent, Modifiers, RepeatInfo};
use zeroize::Zeroize;

use super::password::ROOM;
use crate::gpu::{KEY_PACE, key_pace, named_key, wipe_event};

#[derive(PartialEq, Eq)]
pub struct TypedBytes {
    bytes: [u8; ROOM],
    len: usize,
}

impl TypedBytes {
    pub fn from_str(text: &str) -> Option<Self> {
        if text.is_empty() || text.len() > ROOM || text.chars().any(char::is_control) {
            return None;
        }
        let mut bytes = [0_u8; ROOM];
        bytes[..text.len()].copy_from_slice(text.as_bytes());
        Some(Self {
            bytes,
            len: text.len(),
        })
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len]).unwrap_or_default()
    }
}

/// Written by hand so a password never reaches the logs.
impl fmt::Debug for TypedBytes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("TypedBytes(..)")
    }
}

impl Clone for TypedBytes {
    fn clone(&self) -> Self {
        Self {
            bytes: self.bytes,
            len: self.len,
        }
    }
}

impl Drop for TypedBytes {
    fn drop(&mut self) {
        self.bytes.as_mut_slice().zeroize();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Keystroke {
    Enter,
    Escape,
    Backspace,
    Clear,
    Other,
    Typed(TypedBytes),
}

fn keystroke_of(event: &mut KeyEvent, modifiers: &Modifiers) -> Option<Keystroke> {
    let named = named_key(event.keysym);
    let typed = event.utf8.as_deref().and_then(TypedBytes::from_str);
    wipe_event(event);
    match named {
        Some("enter") => Some(Keystroke::Enter),
        Some("escape") => Some(Keystroke::Escape),
        Some("backspace") if modifiers.ctrl => Some(Keystroke::Clear),
        Some("backspace") => Some(Keystroke::Backspace),
        _ if modifiers.ctrl
            && event
                .keysym
                .key_char()
                .is_some_and(|letter| letter.to_ascii_lowercase() == 'u') =>
        {
            Some(Keystroke::Clear)
        }
        _ if !modifiers.ctrl && !modifiers.alt && typed.is_some() => typed.map(Keystroke::Typed),
        _ if named.is_some() || event.keysym.key_char().is_some() || typed.is_some() => {
            Some(Keystroke::Other)
        }
        _ => None,
    }
}

struct Held {
    code: u32,
    key: Keystroke,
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

    pub fn press(&mut self, mut event: KeyEvent, now: Instant) -> Option<Keystroke> {
        self.held = None;
        let code = event.raw_code;
        let key = keystroke_of(&mut event, &self.modifiers)?;
        let repeats = !matches!(key, Keystroke::Enter | Keystroke::Escape);
        self.held = self.pace.filter(|_| repeats).map(|(after, _)| Held {
            code,
            key: key.clone(),
            at: now + after,
        });
        Some(key)
    }

    pub fn release(&mut self, mut event: KeyEvent) {
        wipe_event(&mut event);
        self.held.take_if(|held| held.code == event.raw_code);
    }

    pub fn let_go(&mut self) {
        self.held = None;
    }

    /// The key to press again now, if one is due.
    pub fn repeat(&mut self, now: Instant) -> Option<Keystroke> {
        let (_, every) = self.pace?;
        let held = self.held.as_mut().filter(|held| held.at <= now)?;
        held.at = now + every;
        Some(held.key.clone())
    }

    pub fn next(&self) -> Option<Instant> {
        self.held.as_ref().map(|held| held.at)
    }
}

#[cfg(test)]
#[path = "keyboard_test.rs"]
mod tests;
