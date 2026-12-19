#![forbid(unsafe_code)]

use std::{
    io::Write,
    os::{
        fd::{AsFd, OwnedFd},
        unix::net::UnixStream,
    },
    sync::Arc,
    time::{Duration, Instant},
};

use super::{
    Access, Exported, Image, Lease, Maker, Shared, check_sync_file_status, generation, make_pair,
    next_device_id, offer, upload, validate_sync_status, wait_readable, wait_written,
};
use crate::wake;

struct StubExported;

impl Exported for StubExported {
    fn import(&self, _access: Access) -> Result<Image, String> {
        Ok(Arc::new(()))
    }
}

struct StubMaker(u64);

impl Maker for StubMaker {
    fn make(&self, size: (u32, u32), _fourcc: u32, modifiers: &[u64]) -> Option<Shared> {
        let (sock, _peer) = UnixStream::pair().ok()?;
        let fd: OwnedFd = sock.into();
        let modifier = modifiers.first().copied().unwrap_or(0);
        Some(Shared::new(
            fd,
            size.0 * 4,
            0,
            modifier,
            size,
            self.0,
            Box::new(StubExported),
        ))
    }

    fn upload(&self, _size: (u32, u32), _pixels: &[u8]) -> Option<Image> {
        Some(Arc::new(self.0))
    }

    fn poll(&self) {}
}

#[test]
fn rollover_publishes_generation_and_maker_atomically() {
    let first = next_device_id();
    offer(first, Box::new(StubMaker(first)));
    assert_eq!(generation(), first);

    let second = next_device_id();
    assert_ne!(second, first);
    assert_eq!(generation(), first);

    let [a, b] = make_pair((16, 16), 0, &[7]).expect("pair from first");
    assert_eq!(a.generation(), first);
    assert_eq!(b.generation(), first);
    let (_, upload_gen) = upload((16, 16), &[]).expect("upload from first");
    assert_eq!(upload_gen, first);

    offer(second, Box::new(StubMaker(second)));
    assert_eq!(generation(), second);
    let [c, d] = make_pair((16, 16), 0, &[7]).expect("pair from second");
    assert_eq!(c.generation(), second);
    assert_eq!(d.generation(), second);
    let (_, upload_gen) = upload((16, 16), &[]).expect("upload from second");
    assert_eq!(upload_gen, second);
}

#[test]
fn wait_written_rejects_non_dmabuf_fd() {
    let (sock, _peer) = UnixStream::pair().expect("socket pair");
    let fd: OwnedFd = sock.into();
    assert!(wait_written(&fd).is_err());
}

#[test]
fn sync_file_status_rejects_active_error_and_non_sync_fd() {
    assert!(validate_sync_status(1).is_ok());
    assert!(validate_sync_status(0).is_err());
    assert!(validate_sync_status(-1).is_err());
    assert!(validate_sync_status(-libc::ECANCELED).is_err());

    let (sock, _peer) = UnixStream::pair().expect("socket pair");
    assert!(
        check_sync_file_status(sock.as_fd(), Instant::now() + Duration::from_millis(50)).is_err()
    );
}

#[test]
fn wait_readable_accepts_signaled_and_rejects_timeout_and_hup() {
    let (mut writer, reader) = UnixStream::pair().expect("socket pair");
    assert!(wait_readable(&reader, Instant::now() + Duration::from_millis(10)).is_err());

    writer.write_all(&[1]).expect("write");
    assert!(wait_readable(&reader, Instant::now() + Duration::from_millis(100)).is_ok());

    let (writer, reader) = UnixStream::pair().expect("socket pair");
    drop(writer);
    assert!(wait_readable(&reader, Instant::now() + Duration::from_millis(100)).is_err());
}

#[test]
fn lease_stays_busy_until_last_guard_drops_and_respects_poison() {
    let (waker, woken) = wake::pair().expect("wake pair");
    let lease = Lease::new(Some(waker));
    assert!(lease.is_free());

    let first = lease.acquire();
    assert!(!lease.is_free());
    let second = first.clone();
    drop(first);
    assert!(!lease.is_free());

    drop(second);
    assert!(lease.is_free());

    wait_readable(&woken, Instant::now() + Duration::from_millis(50)).expect("lease woke worker");

    let guard = lease.acquire();
    guard.poison();
    drop(guard);
    assert!(lease.is_poisoned());
    assert!(!lease.is_free());
}
