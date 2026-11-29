//! Reading and writing pipes other programs hold the other end of, giving up after a while rather
//! than waiting on them forever.

use std::{
    fs::File,
    io::{self, Read, Write},
    os::fd::{AsFd, AsRawFd},
    time::{Duration, Instant},
};

/// How long an app pasting is given to read what it asked for.
pub const SEND_WITHIN: Duration = Duration::from_secs(30);

/// Waits until `fd` is ready for `events`, up to `deadline`.
fn ready(fd: &impl AsFd, events: i16, deadline: Instant) -> io::Result<()> {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the other end took too long",
            ));
        }
        let mut waiting = libc::pollfd {
            fd: fd.as_fd().as_raw_fd(),
            events,
            revents: 0,
        };
        let millis = i32::try_from(left.as_millis().max(1)).unwrap_or(i32::MAX);
        match unsafe { libc::poll(&mut waiting, 1, millis) } {
            ready if ready > 0 => return Ok(()),
            0 => {}
            _ => {
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::Interrupted {
                    return Err(error);
                }
            }
        }
    }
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
        ready(&reader, libc::POLLIN, deadline)?;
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
    let fd = file.as_raw_fd();
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    let deadline = Instant::now() + within;
    let mut written = 0;
    while written < data.len() {
        ready(&file, libc::POLLOUT, deadline)?;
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
