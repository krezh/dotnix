use std::fmt;

use crate::secret::wipe;

/// A key held with others, which a panel taking the keyboard is told of as it comes up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modifier {
    Control,
    Shift,
    Alt,
    Super,
}

#[derive(Clone)]
pub struct Key {
    pub name: String,
    /// The text it types, if any.
    pub typed: Option<String>,
    pub control: bool,
    pub shift: bool,
    pub alt: bool,
}

/// Leaves out what was typed, which may be part of a password.
impl fmt::Debug for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Key")
            .field("control", &self.control)
            .field("shift", &self.shift)
            .field("alt", &self.alt)
            .finish_non_exhaustive()
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        wipe(&mut self.name);
        if let Some(typed) = &mut self.typed {
            wipe(typed);
        }
    }
}

#[cfg(test)]
#[path = "key_test.rs"]
mod tests;
