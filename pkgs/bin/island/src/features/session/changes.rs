//! The compositor's word that its windows changed, read only to wake and look again.

use std::{
    io::{self, Read},
    os::{fd::AsRawFd, unix::net::UnixStream},
};

use crate::compositor::Backend;

pub struct Changes(UnixStream);

impl Changes {
    pub fn follow(backend: &dyn Backend) -> Result<Self, String> {
        let stream = backend.window_changes()?;
        stream
            .set_nonblocking(true)
            .map_err(|error| format!("cannot follow the compositor's windows: {error}"))?;
        Ok(Self(stream))
    }

    pub fn fd(&self) -> std::os::fd::RawFd {
        self.0.as_raw_fd()
    }

    /// Reads what has come; false once the compositor has hung up.
    pub fn drain(&mut self) -> bool {
        let mut buffer = [0_u8; 8192];
        loop {
            match self.0.read(&mut buffer) {
                Ok(0) => return false,
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return true,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return false,
            }
        }
    }
}
