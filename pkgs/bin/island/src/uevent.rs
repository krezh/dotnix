//! The kernel's device events, heard over netlink the way udev hears them. Each listener reads
//! the messages it cares about out of them.

#![forbid(unsafe_code)]

use std::{
    io,
    mem::MaybeUninit,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
};

use rustix::{
    io::Errno,
    net::{self, AddressFamily, RecvFlags, SocketFlags, SocketType, netlink},
};

/// The kernel's own multicast group, as opposed to udev's rebroadcast.
const KERNEL: u32 = 1;

const MOST_BYTES: usize = 8192;

pub struct Socket(OwnedFd);

impl Socket {
    pub fn open() -> io::Result<Self> {
        let fd = net::socket_with(
            AddressFamily::NETLINK,
            SocketType::DGRAM,
            SocketFlags::CLOEXEC,
            Some(netlink::KOBJECT_UEVENT),
        )?;
        net::bind(&fd, &netlink::SocketAddrNetlink::new(0, KERNEL))?;
        Ok(Self(fd))
    }

    /// One message read and `parse`d; `None` when it is not one wanted, or some were dropped.
    pub fn read<T>(&self, parse: impl Fn(&[u8]) -> Option<T>) -> io::Result<Option<T>> {
        let mut buffer = [MaybeUninit::<u8>::uninit(); MOST_BYTES];
        match net::recv(&self.0, &mut buffer, RecvFlags::empty()) {
            Ok(((message, _), _)) => Ok(parse(message)),
            Err(Errno::INTR | Errno::NOBUFS) => Ok(None),
            Err(error) => Err(error.into()),
        }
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
