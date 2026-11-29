//! Hears when what the sampler found changes: something mounted or unmounted, a drive, sensor or
//! GPU added or removed.

use std::{
    fs::File,
    io,
    os::fd::{AsFd, AsRawFd},
};

use crate::uevent::{self, Socket};

/// Those whose devices the sampler reads.
const SUBSYSTEMS: [&[u8]; 3] = [b"block", b"hwmon", b"drm"];

pub(super) fn wanted(message: &[u8]) -> Option<()> {
    let action = uevent::field(message, "ACTION")?;
    let subsystem = uevent::field(message, "SUBSYSTEM")?;
    (matches!(action, b"add" | b"remove" | b"move") && SUBSYSTEMS.contains(&subsystem))
        .then_some(())
}

/// Calls `changed` each time, until it says to stop.
pub(super) fn follow(mut changed: impl FnMut() -> bool) -> io::Result<()> {
    let mounts = File::open("/proc/self/mountinfo")?;
    let socket = Socket::open()?;
    let mut fds = [
        libc::pollfd {
            fd: mounts.as_raw_fd(),
            events: libc::POLLPRI,
            revents: 0,
        },
        libc::pollfd {
            fd: socket.as_fd().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    loop {
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, -1) };
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        let mut heard = fds[0].revents & (libc::POLLPRI | libc::POLLERR) != 0;
        if fds[1].revents & libc::POLLIN != 0 {
            heard |= socket.read(wanted)?.is_some();
        }
        if heard && !changed() {
            return Ok(());
        }
    }
}

#[cfg(test)]
#[path = "changes_test.rs"]
mod tests;
