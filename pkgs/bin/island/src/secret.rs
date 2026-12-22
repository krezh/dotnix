//! Text that must not outlive its use, such as a password being typed: wiped when dropped, cut or
//! moved to a bigger buffer, and never shown in logs.

#![forbid(unsafe_code)]

use std::fmt;

use zeroize::Zeroize;

#[derive(Default, PartialEq, Eq)]
pub struct SecretString(String);

impl SecretString {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn push_str(&mut self, text: &str) {
        let needed = self.0.len() + text.len();
        if needed > self.0.capacity() {
            // Growing in place would leave the old buffer behind unwiped.
            let mut grown = String::with_capacity(needed.max(64).next_power_of_two());
            grown.push_str(&self.0);
            wipe(&mut self.0);
            self.0 = grown;
        }
        self.0.push_str(text);
    }

    /// Keeps the first `len` bytes and wipes the rest.
    pub fn truncate(&mut self, len: usize) {
        if let Some(cut) = self.0.get_mut(len..) {
            cut.zeroize();
            self.0.truncate(len);
        }
    }
}

/// Overwrites `text` and leaves it empty.
pub fn wipe(text: &mut String) {
    text.as_mut_str().zeroize();
    text.clear();
}

impl From<&str> for SecretString {
    fn from(text: &str) -> Self {
        let mut secret = Self::default();
        secret.push_str(text);
        secret
    }
}

impl Clone for SecretString {
    fn clone(&self) -> Self {
        Self::from(self.as_str())
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SecretString(..)")
    }
}

impl Drop for SecretString {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

#[cfg(test)]
#[path = "secret_test.rs"]
mod tests;
