use std::{
    cell::RefCell,
    io::{self, ErrorKind},
    os::{fd::AsFd, unix::net::UnixStream},
    time::Duration,
};

use rustix::event::PollFlags;

use super::{pair, poll_pair, poll_with};
use crate::time::poll_timeout;

#[test]
fn poll_pair_reports_pollout_and_runs_hooks() {
    let (conn, _peer) = UnixStream::pair().expect("socket pair");
    let (_waker, woken) = pair().expect("wake pair");
    let events = RefCell::new(Vec::new());

    let (conn_revents, wake_revents) = poll_pair(
        conn.as_fd(),
        woken.as_fd(),
        Some(poll_timeout(Duration::from_millis(100))),
        true,
        || {
            events.borrow_mut().push("before");
            Ok(())
        },
        || {
            events.borrow_mut().push("after");
            Ok(())
        },
    )
    .expect("hooks")
    .expect("poll");

    assert_eq!(*events.borrow(), ["before", "after"]);
    assert!(conn_revents.contains(PollFlags::OUT));
    assert!(!wake_revents.contains(PollFlags::IN));
}

#[test]
fn poll_pair_without_want_write_does_not_report_pollout() {
    let (conn, _peer) = UnixStream::pair().expect("socket pair");
    let (waker, woken) = pair().expect("wake pair");
    waker.wake();

    let (conn_revents, wake_revents) = poll_pair(
        conn.as_fd(),
        woken.as_fd(),
        Some(poll_timeout(Duration::from_millis(100))),
        false,
        || Ok(()),
        || Ok(()),
    )
    .expect("hooks")
    .expect("poll");

    assert!(!conn_revents.contains(PollFlags::OUT));
    assert!(wake_revents.contains(PollFlags::IN));
}

#[test]
fn poll_hooks_surface_errors_and_preserve_poll_errno() {
    let (conn, _peer) = UnixStream::pair().expect("socket pair");
    let (_waker, woken) = pair().expect("wake pair");
    let after_ran = RefCell::new(false);

    let err = poll_pair(
        conn.as_fd(),
        woken.as_fd(),
        Some(poll_timeout(Duration::from_millis(100))),
        true,
        || Err("before failed".to_owned()),
        || {
            *after_ran.borrow_mut() = true;
            Ok(())
        },
    )
    .unwrap_err();
    assert_eq!(err, "before failed");
    assert!(!*after_ran.borrow());

    let err = poll_pair(
        conn.as_fd(),
        woken.as_fd(),
        Some(poll_timeout(Duration::from_millis(100))),
        true,
        || Ok(()),
        || Err("after failed".to_owned()),
    )
    .unwrap_err();
    assert_eq!(err, "after failed");

    let mut rearmed = false;
    let result = poll_with(
        || Err::<(), _>(io::Error::from_raw_os_error(libc::EINTR)),
        || Ok(()),
        || {
            rearmed = true;
            let _ = std::fs::File::open("").unwrap_err();
            Ok(())
        },
    )
    .expect("hooks");
    assert!(rearmed);
    assert_eq!(result.unwrap_err().kind(), ErrorKind::Interrupted);
}
