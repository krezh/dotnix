//! Hears when what the sampler found changes: something mounted or unmounted, a drive, sensor or
//! GPU added or removed.

#![forbid(unsafe_code)]

use std::{fs::File, io};

use rustix::event::{PollFd, PollFlags, poll};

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
        PollFd::new(&mounts, PollFlags::PRI),
        PollFd::new(&socket, PollFlags::IN),
    ];
    loop {
        rustix::io::retry_on_intr(|| poll(&mut fds, None))?;
        let mut heard = fds[0].revents().intersects(PollFlags::PRI | PollFlags::ERR);
        if fds[1].revents().contains(PollFlags::IN) {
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
