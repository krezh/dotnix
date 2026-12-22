use std::os::unix::net::UnixStream;
use std::time::Duration;

use anyhow::Context;
use wayland_client::Connection;

use super::{CaptureTimeout, dispatch_until};

#[test]
fn a_silent_compositor_times_out_and_stays_recognizable_through_context() {
    let (client, _compositor) = UnixStream::pair().unwrap();
    let connection = Connection::from_socket(client).unwrap();
    let mut queue = connection.new_event_queue::<()>();
    let error = dispatch_until(&mut queue, &mut (), Duration::from_millis(20), |_| false)
        .context("Waiting for the compositor to copy the frame")
        .unwrap_err();
    assert!(error.is::<CaptureTimeout>());
}

#[test]
fn a_closed_connection_is_not_a_timeout() {
    let (client, compositor) = UnixStream::pair().unwrap();
    let connection = Connection::from_socket(client).unwrap();
    drop(compositor);
    let mut queue = connection.new_event_queue::<()>();
    let error = dispatch_until(&mut queue, &mut (), Duration::from_secs(5), |_| false).unwrap_err();
    assert!(!error.is::<CaptureTimeout>());
}
