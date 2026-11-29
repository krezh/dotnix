//! The kernel's device events, heard over netlink the way udev hears them. Each listener reads
//! the messages it cares about out of them.

use std::{
    io, mem,
    os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd},
};

/// The kernel's own multicast group, as opposed to udev's rebroadcast.
const KERNEL: u32 = 1;

const MOST_BYTES: usize = 8192;

pub struct Socket(OwnedFd);

impl Socket {
    pub fn open() -> io::Result<Self> {
        let fd = unsafe {
            libc::socket(
                libc::AF_NETLINK,
                libc::SOCK_DGRAM | libc::SOCK_CLOEXEC,
                libc::NETLINK_KOBJECT_UEVENT,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        let mut address: libc::sockaddr_nl = unsafe { mem::zeroed() };
        address.nl_family = libc::AF_NETLINK as libc::sa_family_t;
        address.nl_groups = KERNEL;
        let bound = unsafe {
            libc::bind(
                fd.as_raw_fd(),
                (&raw const address).cast(),
                mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
            )
        };
        if bound < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(fd))
    }

    /// One message read and `parse`d; `None` when it is not one wanted, or some were dropped.
    pub fn read<T>(&self, parse: impl Fn(&[u8]) -> Option<T>) -> io::Result<Option<T>> {
        let mut buffer = [0u8; MOST_BYTES];
        let read = unsafe {
            libc::recv(
                self.0.as_raw_fd(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                0,
            )
        };
        if read < 0 {
            let error = io::Error::last_os_error();
            return match error.raw_os_error() {
                Some(libc::EINTR | libc::ENOBUFS) => Ok(None),
                _ => Err(error),
            };
        }
        Ok(parse(&buffer[..read as usize]))
    }

    /// Waits for the next message `parse` wants.
    pub fn next<T>(&self, parse: impl Fn(&[u8]) -> Option<T>) -> io::Result<T> {
        loop {
            if let Some(found) = self.read(&parse)? {
                return Ok(found);
            }
        }
    }
}

impl AsFd for Socket {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

/// A message is `action@devpath` and then `KEY=value` fields, each ending in a NUL.
pub fn field<'a>(message: &'a [u8], key: &str) -> Option<&'a [u8]> {
    message.split(|&byte| byte == 0).find_map(|field| {
        field
            .strip_prefix(key.as_bytes())
            .and_then(|rest| rest.strip_prefix(b"="))
    })
}
