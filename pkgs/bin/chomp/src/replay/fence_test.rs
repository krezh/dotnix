use super::{
    export_sync_file, retry_interrupted, sync_file_status, validate_sync_status, wait_readable,
};
use nix::errno::Errno;
use std::net::Shutdown;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

#[test]
fn fence_wait_checks_readiness_at_deadline_and_rejects_hangup_with_data() {
    let (reader, writer) = UnixStream::pair().unwrap();
    let deadline = Instant::now();
    assert!(wait_readable(reader.as_fd(), deadline).is_err());
    nix::unistd::write(&writer, &[1]).unwrap();
    wait_readable(reader.as_fd(), deadline).unwrap();
    writer.shutdown(Shutdown::Both).unwrap();
    assert!(wait_readable(reader.as_fd(), deadline).is_err());
}

#[test]
fn sync_status_and_dmabuf_wait_reject_invalid_inputs() {
    assert!(validate_sync_status(1).is_ok());
    assert!(validate_sync_status(0).is_err());
    assert!(validate_sync_status(-libc::ETIMEDOUT).is_err());

    let memfd = nix::sys::memfd::memfd_create(
        c"chomp-test-non-dmabuf",
        nix::sys::memfd::MFdFlags::MFD_CLOEXEC,
    )
    .unwrap();
    let deadline = Instant::now();
    assert!(export_sync_file(memfd.as_fd(), deadline).is_err());
    assert!(sync_file_status(memfd.as_fd(), deadline).is_err());
}

#[test]
fn interrupted_fence_calls_retry_only_within_the_original_deadline() {
    let now = Instant::now();
    let later = now + Duration::from_secs(60);
    for (deadline, error, expected) in [
        (later, Errno::EINTR, Ok(())),
        (now, Errno::EINTR, Err(Errno::EINTR)),
        (later, Errno::EIO, Err(Errno::EIO)),
    ] {
        let mut attempts = [Err(error), Ok(())].into_iter();
        assert_eq!(
            retry_interrupted(deadline, || attempts.next().unwrap()),
            expected
        );
    }
}
