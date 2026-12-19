//! Reading and writing pipes other programs hold the other end of, giving up after a while rather
//! than waiting on them forever.

#![forbid(unsafe_code)]

use std::{
    fs::File,
    io::{self, Read, Write},
    os::fd::AsFd,
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags},
    fs::{OFlags, fcntl_getfl, fcntl_setfl},
};

/// How long an app pasting is given to read what it asked for.
pub const SEND_WITHIN: Duration = Duration::from_secs(30);

/// Waits until `fd` is ready for `events`, up to `deadline`.
fn ready(fd: &impl AsFd, events: PollFlags, deadline: Instant) -> io::Result<()> {
    let mut waiting = [PollFd::new(fd, events)];
    if Instant::now() >= deadline || crate::time::poll_until(&mut waiting, deadline)? == 0 {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "the other end took too long",
        ));
    }
    Ok(())
}

pub fn readable(fd: &impl AsFd, deadline: Instant) -> io::Result<()> {
    ready(fd, PollFlags::IN, deadline)
}

/// Up to `most` bytes, until the writer closes its end or `within` has passed.
pub fn read_within(
    mut reader: impl Read + AsFd,
    most: usize,
    within: Duration,
) -> io::Result<Vec<u8>> {
    let deadline = Instant::now() + within;
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 8192];
    while bytes.len() < most {
        readable(&reader, deadline)?;
        let read = match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        bytes.extend_from_slice(&chunk[..read.min(most - bytes.len())]);
    }
    Ok(bytes)
}

/// All of `data`, unless the reader stops taking it for `within`.
pub fn write_within(mut file: File, data: &[u8], within: Duration) -> io::Result<()> {
    fcntl_setfl(&file, fcntl_getfl(&file)? | OFlags::NONBLOCK)?;
    let deadline = Instant::now() + within;
    let mut written = 0;
    while written < data.len() {
        ready(&file, PollFlags::OUT, deadline)?;
        match file.write(&data[written..]) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(count) => written += count,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                ) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "pipe_test.rs"]
mod tests;
