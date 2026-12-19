//! What has been typed, kept in one place in memory and wiped once it is done with.

use std::io;

use memmap2::{Advice, MmapMut};
use tracing::warn;
use zeroize::Zeroize;

/// Longer than any password PAM takes.
pub(super) const ROOM: usize = 512;

fn page_size() -> usize {
    let size = rustix::param::page_size();
    if size.is_power_of_two() { size } else { 4096 }
}

struct SecretPage {
    mapping: MmapMut,
    capacity: usize,
    #[cfg(test)]
    locked: bool,
}

impl SecretPage {
    fn new(capacity: usize) -> Result<Self, String> {
        if capacity == 0 {
            return Err("secret page capacity must be positive".to_owned());
        }
        let size = capacity
            .checked_next_multiple_of(page_size())
            .ok_or_else(|| "secret page size overflow".to_owned())?;
        let mut mapping =
            MmapMut::map_anon(size).map_err(|error| format!("cannot map secret page: {error}"))?;
        if let Err(error) = mapping.advise(Advice::DontDump) {
            warn!("cannot exclude secret page from dumps: {error}");
        }
        // memmap2 lacks WIPEONFORK. The entire private anonymous mapping is still empty.
        #[expect(unsafe_code)]
        let result =
            unsafe { libc::madvise(mapping.as_mut_ptr().cast(), size, libc::MADV_WIPEONFORK) };
        if result != 0 {
            let error = io::Error::last_os_error();
            let protected = if error.raw_os_error() == Some(libc::EINVAL) {
                mapping.advise(Advice::DontFork)
            } else {
                Err(error)
            };
            if let Err(error) = protected {
                warn!("cannot protect secret page across fork: {error}");
            }
        }
        let lock = mapping.lock();
        if let Err(error) = &lock {
            warn!("cannot lock secret page in memory: {error}");
        }
        Ok(Self {
            mapping,
            capacity,
            #[cfg(test)]
            locked: lock.is_ok(),
        })
    }

    fn as_slice(&self) -> &[u8] {
        &self.mapping[..self.capacity]
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        &mut self.mapping[..self.capacity]
    }
}

impl Drop for SecretPage {
    fn drop(&mut self) {
        // Unmapping releases the lock, so the page stays locked through the wipe.
        self.as_mut_slice().zeroize();
    }
}

pub struct SecretBytes {
    page: SecretPage,
    len: usize,
}

impl SecretBytes {
    pub fn new(len: usize) -> Result<Self, String> {
        Ok(Self {
            page: SecretPage::new(len.max(1))?,
            len,
        })
    }

    pub fn from_slice(bytes: &[u8]) -> Result<Self, String> {
        let mut secret = Self::new(bytes.len())?;
        secret.as_mut_bytes().copy_from_slice(bytes);
        Ok(secret)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.page.as_slice()[..self.len]
    }

    pub fn as_mut_bytes(&mut self) -> &mut [u8] {
        &mut self.page.as_mut_slice()[..self.len]
    }
}

pub struct Password {
    page: SecretPage,
    length: usize,
}

impl Password {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            page: SecretPage::new(ROOM)?,
            length: 0,
        })
    }

    /// Whether there was room for `text`.
    pub fn push(&mut self, text: &str) -> bool {
        let end = self.length + text.len();
        if end >= ROOM {
            return false;
        }
        self.page.as_mut_slice()[self.length..end].copy_from_slice(text.as_bytes());
        self.length = end;
        true
    }

    /// Takes back the last character.
    pub fn pop(&mut self) {
        while self.length > 0 {
            self.length -= 1;
            let slot = &mut self.page.as_mut_slice()[self.length];
            let byte = *slot;
            slot.zeroize();
            let starts = byte & 0b1100_0000 != 0b1000_0000;
            if starts {
                break;
            }
        }
    }

    pub fn clear(&mut self) {
        self.page.as_mut_slice().zeroize();
        self.length = 0;
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub fn bytes(&self) -> &[u8] {
        &self.page.as_slice()[..self.length]
    }
}

#[cfg(test)]
#[path = "password_test.rs"]
mod tests;
