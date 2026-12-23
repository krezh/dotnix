use std::path::Path;

use super::{Streamed, command, parse, project_folder, question};
use crate::features::ai::{chat::converse::Which, settings::ClaudePermissions};

#[test]
fn a_question_is_one_user_message_line() {
    let line = question("what is \"jq\"?\nshort");
    assert!(!line.contains('\n'));
    let value: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(value["type"], "user");
    assert_eq!(value["message"]["role"], "user");
    assert_eq!(value["message"]["content"], "what is \"jq\"?\nshort");
    assert!(value["parent_tool_use_id"].is_null());
}

#[test]
fn stream_lines_read_as_session_text_and_result() {
    assert_eq!(
        parse(r#"{"type":"system","subtype":"init","session_id":"9ebe","tools":[]}"#),
        Some(Streamed::Session("9ebe".to_owned()))
    );
    assert_eq!(
        parse(
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"ok"}}}"#
        ),
        Some(Streamed::Text("ok".to_owned()))
    );
    assert_eq!(
        parse(r#"{"type":"assistant","message":{"content":[{"type":"text","text":"ok"}]}}"#),
        Some(Streamed::Whole("ok".to_owned()))
    );
    assert_eq!(
        parse(r#"{"type":"result","subtype":"success","is_error":false,"result":"ok"}"#),
        Some(Streamed::Done(Ok(())))
    );
    assert_eq!(
        parse(r#"{"type":"result","is_error":true,"result":"rate limited"}"#),
        Some(Streamed::Done(Err("rate limited".to_owned())))
    );
    assert_eq!(parse(r#"{"type":"rate_limit_event"}"#), None);
    assert_eq!(parse("not json"), None);
}

#[test]
fn block_starts_read_as_tools_and_paragraphs() {
    assert_eq!(
        parse(
            r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"toolu_1","name":"WebSearch","input":{}}}}"#
        ),
        Some(Streamed::Tool("WebSearch".to_owned()))
    );
    assert_eq!(
        parse(
            r#"{"type":"stream_event","event":{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}}"#
        ),
        Some(Streamed::Paragraph)
    );
    assert_eq!(
        parse(
            r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}}"#
        ),
        None
    );
    assert_eq!(
        parse(
            r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{"}}}"#
        ),
        None
    );
}

#[test]
fn a_finished_tool_call_reads_as_what_it_was_used_on() {
    assert_eq!(
        parse(
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"WebSearch","input":{"query":"dreadsteed"}}]}}"#
        ),
        Some(Streamed::Used(
            "WebSearch".to_owned(),
            "dreadsteed".to_owned()
        ))
    );
    assert_eq!(
        parse(
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"WebFetch","input":{"url":"https://x.org","prompt":"p"}}]}}"#
        ),
        Some(Streamed::Used(
            "WebFetch".to_owned(),
            "https://x.org".to_owned()
        ))
    );
}

#[test]
fn project_folders_follow_claude_codes_naming() {
    assert_eq!(
        project_folder(Path::new("/run/user/1000/island/chat")),
        "-run-user-1000-island-chat"
    );
}

#[test]
fn command_applies_configured_tool_permissions() {
    let args = |permissions: &ClaudePermissions| -> Vec<String> {
        command(
            "claude",
            "haiku",
            "low",
            Which::New,
            Path::new("/tmp"),
            "prompt",
            permissions,
        )
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
    };

    let default_args = args(&ClaudePermissions::default());
    assert!(
        default_args
            .windows(2)
            .any(|w| w == ["--tools", "WebSearch,WebFetch"])
    );
    assert!(
        default_args
            .windows(2)
            .any(|w| w == ["--allowedTools", "WebSearch"])
    );
    assert!(
        default_args
            .windows(2)
            .any(|w| w == ["--allowedTools", "WebFetch"])
    );
    assert!(!default_args.iter().any(|arg| arg == "--disallowedTools"));

    let empty = args(&ClaudePermissions {
        tools: Vec::new(),
        allow: Vec::new(),
        deny: vec!["Bash(rm *)".to_owned()],
    });
    assert!(empty.windows(2).any(|w| w == ["--tools", ""]));
    assert!(!empty.iter().any(|arg| arg == "--allowedTools"));
    assert!(
        empty
            .windows(2)
            .any(|w| w == ["--disallowedTools", "Bash(rm *)"])
    );
}
