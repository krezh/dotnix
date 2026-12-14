//! What has been typed, kept in one place in memory and wiped once it is done with.

use std::{ptr, sync::atomic};

/// Longer than any password PAM takes.
const ROOM: usize = 512;

pub struct Password {
    bytes: Box<[u8; ROOM]>,
    length: usize,
}

impl Default for Password {
    fn default() -> Self {
        let bytes = Box::new([0; ROOM]);
        // Kept out of swap where that is allowed; it is wiped either way.
        unsafe { libc::mlock(bytes.as_ptr().cast(), ROOM) };
        Self { bytes, length: 0 }
    }
}

impl Password {
    /// Whether there was room for `text`.
    pub fn push(&mut self, text: &str) -> bool {
        let end = self.length + text.len();
        // One byte stays free, ending it as C wants.
        if end >= ROOM {
            return false;
        }
        self.bytes[self.length..end].copy_from_slice(text.as_bytes());
        self.length = end;
        true
    }

    /// Takes back the last character.
    pub fn pop(&mut self) {
        while self.length > 0 {
            self.length -= 1;
            let byte = std::mem::take(&mut self.bytes[self.length]);
            let starts = byte & 0b1100_0000 != 0b1000_0000;
            if starts {
                break;
            }
        }
    }

    pub fn clear(&mut self) {
        wipe(&mut self.bytes[..]);
        self.length = 0;
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}

/// Zeroes `bytes`.
pub fn wipe(bytes: &mut [u8]) {
    for byte in bytes.iter_mut() {
        // The compiler may not leave it out as a write nothing reads.
        unsafe { ptr::write_volatile(byte, 0) };
    }
    atomic::compiler_fence(atomic::Ordering::SeqCst);
}

impl Drop for Password {
    fn drop(&mut self) {
        self.clear();
        unsafe { libc::munlock(self.bytes.as_ptr().cast(), ROOM) };
    }
}

#[cfg(test)]
#[path = "password_test.rs"]
mod tests;
