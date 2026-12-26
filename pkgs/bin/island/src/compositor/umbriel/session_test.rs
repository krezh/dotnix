use std::mem::size_of;

use super::{RawClient, RawLayer, checked_peer_pid};

#[test]
fn reads_windows_with_their_process() {
    let clients: Vec<RawClient> = serde_json::from_str(
        r#"[{"id":"abc","app_id":"kitty","title":"shell","pid":4321,"workspace":"ws-1"},
            {"id":"def","app_id":"steam","title":"","pid":-1}]"#,
    )
    .unwrap();
    assert_eq!(clients[0].id, "abc");
    assert_eq!(clients[0].pid, 4321);
    assert_eq!(clients[1].pid, -1);
}

#[test]
fn refuses_windows_and_layers_it_cannot_read() {
    assert!(serde_json::from_str::<Vec<RawClient>>(r#"[{"id":"abc"}]"#).is_err());
    assert!(serde_json::from_str::<Vec<RawClient>>(r#"[{"id":"abc","pid":"12"}]"#).is_err());
    assert!(serde_json::from_str::<Vec<RawLayer>>(r#"[{"namespace":"bar"}]"#).is_err());
}

#[test]
fn peer_credentials_require_full_ucred_length_and_user_pid() {
    let expected = size_of::<libc::ucred>() as libc::socklen_t;
    assert_eq!(checked_peer_pid(expected, expected, 4242), Ok(4242));
    assert!(checked_peer_pid(expected - 1, expected, 4242).is_err());
    assert!(checked_peer_pid(expected, expected, 1).is_err());
    assert!(checked_peer_pid(expected, expected, 0).is_err());
}
