use super::{AgyStream, Streamed, chat_settings, question};
use crate::features::ai::providers::agy::settings::{AgyPermissionMode, AgyPermissions};

#[test]
fn a_question_is_one_user_event_line() {
    let line = question("what is \"jq\"?\nshort");
    assert!(!line.contains('\n'));
    let value: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(value["event"], "user");
    assert_eq!(value["message"]["content"], "what is \"jq\"?\nshort");
    assert!(value.get("type").is_none());
}

#[test]
fn agy_stream_reads_init_deltas_tools_and_results() {
    let mut stream = AgyStream::default();
    assert_eq!(
        stream.parse(r#"{"event":"init","conversation_id":"conv-1","init":{"cwd":"/tmp"}}"#),
        vec![Streamed::Session("conv-1".to_owned())]
    );
    assert_eq!(
        stream.parse(
            r#"{"event":"step_update","step_update":{"step_index":1,"state":"ACTIVE","step_type":"agent_response","text_delta":"Hel"}}"#
        ),
        vec![Streamed::Text("Hel".to_owned())]
    );
    assert_eq!(
        stream.parse(
            r#"{"event":"step_update","step_update":{"step_index":1,"state":"DONE","step_type":"agent_response","text_delta":"lo"}}"#
        ),
        vec![Streamed::Text("lo".to_owned())]
    );
    assert_eq!(
        stream.parse(
            r#"{"event":"step_update","step_update":{"step_index":2,"state":"ACTIVE","step_type":"tool","tool_name":"search_web"}}"#
        ),
        vec![Streamed::Tool("search_web".to_owned())]
    );
    assert_eq!(
        stream.parse(
            r#"{"event":"step_update","step_update":{"step_index":2,"state":"DONE","step_type":"tool","tool_name":"search_web","tool_info":{"name":"search_web","parameters":{"query":"rust"}}}}"#
        ),
        vec![Streamed::Used("search_web".to_owned(), "rust".to_owned())]
    );
    assert_eq!(
        stream.parse(
            r#"{"event":"step_update","step_update":{"step_index":3,"state":"DONE","step_type":"tool","tool_info":{"name":"read_url_content","parameters":{"Url":"https://example.org"}}}}"#
        ),
        vec![Streamed::Used(
            "read_url_content".to_owned(),
            "https://example.org".to_owned()
        )]
    );
    assert_eq!(
        stream.parse(
            r#"{"event":"step_update","step_update":{"step_index":4,"state":"DONE","step_type":"agent_response","text_delta":"Next"}}"#
        ),
        vec![Streamed::Paragraph, Streamed::Text("Next".to_owned())]
    );
    assert_eq!(
        stream.parse(r#"{"event":"result","result":{"status":"SUCCESS","response":"Hello Next"}}"#),
        vec![
            Streamed::Whole("Hello Next".to_owned()),
            Streamed::Done(Ok(()))
        ]
    );
    // A new turn starts without inserting a paragraph break before its first delta.
    assert_eq!(
        stream.parse(
            r#"{"event":"step_update","step_update":{"step_index":5,"state":"ACTIVE","step_type":"agent_response","text_delta":"Again"}}"#
        ),
        vec![Streamed::Text("Again".to_owned())]
    );
    assert_eq!(
        stream.parse(r#"{"event":"result","result":{"status":"ERROR","error":"quota hit"}}"#),
        vec![Streamed::Done(Err("quota hit".to_owned()))]
    );
    assert_eq!(
        stream.parse(r#"{"event":"result","result":{"status":"CANCELED"}}"#),
        vec![Streamed::Done(Err(
            "Antigravity cannot answer (CANCELED)".to_owned()
        ))]
    );
    assert!(stream.parse("not json").is_empty());
}

#[test]
fn chat_settings_serializes_default_and_custom_permissions() {
    let default: serde_json::Value =
        serde_json::from_str(&chat_settings(&AgyPermissions::default())).unwrap();
    assert_eq!(default["toolPermission"], "request-review");
    assert_eq!(default["notifications"], false);
    assert_eq!(
        default["permissions"]["allow"],
        serde_json::json!(["read_url(*)"])
    );
    assert_eq!(default["permissions"]["ask"], serde_json::json!([]));
    assert_eq!(
        default["permissions"]["deny"],
        serde_json::json!([
            "command(*)",
            "write_file(*)",
            "read_file(*)",
            "mcp(*)",
            "execute_url(*)",
            "download_url(*)",
        ])
    );

    let custom: serde_json::Value = serde_json::from_str(&chat_settings(&AgyPermissions {
        mode: AgyPermissionMode::ProceedInSandbox,
        allow: vec!["read_url(*)".to_owned(), "command(git status)".to_owned()],
        ask: vec!["command(git push)".to_owned()],
        deny: vec!["write_file(.env)".to_owned()],
    }))
    .unwrap();
    assert_eq!(custom["toolPermission"], "proceed-in-sandbox");
    assert_eq!(
        custom["permissions"]["allow"],
        serde_json::json!(["read_url(*)", "command(git status)"])
    );
    assert_eq!(
        custom["permissions"]["ask"],
        serde_json::json!(["command(git push)"])
    );
    assert_eq!(
        custom["permissions"]["deny"],
        serde_json::json!(["write_file(.env)"])
    );
}
