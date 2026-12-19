//! Waking a worker that sleeps on file descriptors: whatever asks it for something holds a
//! [`Waker`], and the worker sleeps on its [`Woken`] end beside its own, such as a Wayland
//! connection in [`wait`].

#![forbid(unsafe_code)]

use std::{
    io::{self, ErrorKind, Read, Write},
    os::{
        fd::{AsFd, AsRawFd, BorrowedFd, RawFd},
        unix::net::UnixStream,
    },
    sync::Arc,
    time::Instant,
};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use wayland_backend::client::{ReadEventsGuard, WaylandError};

#[derive(Clone)]
pub struct Waker(Arc<UnixStream>);

impl Waker {
    pub fn wake(&self) {
        let _ = (&*self.0).write(&[1]);
    }
}

pub struct Woken(UnixStream);

impl Woken {
    /// Takes in every wake so far, so the next sleep lasts until another.
    pub fn drain(&self) {
        let mut buffer = [0; 64];
        loop {
            match (&self.0).read(&mut buffer) {
                Ok(read) if read > 0 => {}
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                _ => break,
            }
        }
    }

    pub fn try_clone(&self) -> io::Result<Self> {
        self.0.try_clone().map(Self)
    }
}

impl AsFd for Woken {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl AsRawFd for Woken {
    fn as_raw_fd(&self) -> RawFd {
        self.0.as_raw_fd()
    }
}

pub fn pair() -> io::Result<(Waker, Woken)> {
    let (reader, writer) = UnixStream::pair()?;
    reader.set_nonblocking(true)?;
    writer.set_nonblocking(true)?;
    Ok((Waker(Arc::new(writer)), Woken(reader)))
}

fn poll_with<T>(
    poll: impl FnOnce() -> io::Result<T>,
    before_poll: impl FnOnce() -> Result<(), String>,
    after_poll: impl FnOnce() -> Result<(), String>,
) -> Result<io::Result<T>, String> {
    before_poll()?;
    let result = poll();
    after_poll()?;
    Ok(result)
}

fn poll_pair(
    connection_fd: BorrowedFd<'_>,
    wake: BorrowedFd<'_>,
    timeout: Option<Timespec>,
    want_write: bool,
    before_poll: impl FnOnce() -> Result<(), String>,
    after_poll: impl FnOnce() -> Result<(), String>,
) -> Result<io::Result<(PollFlags, PollFlags)>, String> {
    let mut events = PollFlags::IN;
    if want_write {
        events |= PollFlags::OUT;
    }
    let mut fds = [
        PollFd::from_borrowed_fd(connection_fd, events),
        PollFd::from_borrowed_fd(wake, PollFlags::IN),
    ];
    poll_with(
        || {
            poll(&mut fds, timeout.as_ref())?;
            Ok((fds[0].revents(), fds[1].revents()))
        },
        before_poll,
        after_poll,
    )
}

/// Sleeps until the compositor sends something, `wake` can be read or `until` comes, then reads
/// what the compositor sent. Whether `wake` can be read; it is left for its owner to drain.
pub fn wait(
    read: ReadEventsGuard,
    wake: BorrowedFd<'_>,
    until: Option<Instant>,
) -> Result<bool, String> {
    wait_with(read, wake, until, false, || Ok(()), || Ok(()))
}

pub fn wait_with(
    read: ReadEventsGuard,
    wake: BorrowedFd<'_>,
    until: Option<Instant>,
    want_write: bool,
    before_poll: impl FnOnce() -> Result<(), String>,
    after_poll: impl FnOnce() -> Result<(), String>,
) -> Result<bool, String> {
    let timeout =
        until.map(|at| crate::time::poll_timeout(at.saturating_duration_since(Instant::now())));
    let (conn_revents, wake_revents) = match poll_pair(
        read.connection_fd(),
        wake,
        timeout,
        want_write,
        before_poll,
        after_poll,
    )? {
        Ok(revents) => revents,
        Err(error) if error.kind() == ErrorKind::Interrupted => return Ok(false),
        Err(error) => return Err(error.to_string()),
    };
    if conn_revents.contains(PollFlags::IN) {
        match read.read() {
            Ok(_) => {}
            Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
            Err(error) => return Err(error.to_string()),
        }
    } else if conn_revents.intersects(PollFlags::HUP | PollFlags::ERR) {
        return Err("the compositor closed the connection".to_owned());
    }
    Ok(wake_revents.contains(PollFlags::IN))
}

#[cfg(test)]
#[path = "wake_test.rs"]
mod tests;
