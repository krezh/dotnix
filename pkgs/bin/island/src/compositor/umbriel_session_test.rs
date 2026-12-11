use super::{RawClient, RawLayer};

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
