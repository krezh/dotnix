use serde_json::{Value, json};

use super::{MOST_LINES, subject};
use crate::features::ai::sessions::session::LineKind;

fn shown(tool: &str, input: &Value) -> Vec<(LineKind, String)> {
    subject(tool, input)
        .into_iter()
        .map(|line| (line.kind, line.text))
        .collect()
}

fn same(text: &str) -> (LineKind, String) {
    (LineKind::Same, text.to_owned())
}

#[test]
fn an_mcp_tool_shows_its_arguments() {
    let input = json!({ "ids": [1], "namespace": "default", "text": "one\ntwo" });
    assert_eq!(
        shown("mcp__cluster__delete", &input),
        [
            same("ids:"),
            same("["),
            same("  1"),
            same("]"),
            same("namespace: default"),
            same("text:"),
            same("one"),
            same("two"),
        ]
    );
}

#[test]
fn an_edit_shows_what_it_changes() {
    let input = json!({
        "file_path": "/a", "old_string": "x", "new_string": "y", "replace_all": true,
    });
    assert_eq!(
        shown("Edit", &input),
        [
            same("/a"),
            same("replace_all: true"),
            (LineKind::Removed, "x".to_owned()),
            (LineKind::Added, "y".to_owned()),
        ]
    );
}

#[test]
fn a_plan_and_a_written_file_show_in_full() {
    assert_eq!(
        shown("ExitPlanMode", &json!({ "plan": "First\nThen" })),
        [same("First"), same("Then")]
    );
    assert_eq!(
        shown("Write", &json!({ "file_path": "/a", "content": "hi" })),
        [same("/a"), (LineKind::Added, "hi".to_owned())]
    );
}

#[test]
fn a_command_shows_what_it_asks_for_besides() {
    let input = json!({
        "command": "ls", "description": "List", "dangerouslyDisableSandbox": true,
    });
    assert_eq!(
        shown("Bash", &input),
        [same("ls"), same("dangerouslyDisableSandbox: true")]
    );
}

#[test]
fn what_is_left_out_is_said() {
    let content = "line\n".repeat(MOST_LINES + 9);
    let all = shown("Write", &json!({ "file_path": "/a", "content": content }));
    assert_eq!(all.len(), MOST_LINES + 1);
    assert_eq!(all.last(), Some(&same("… 10 more lines")));
    let wide = shown("Bash", &json!({ "command": "ä".repeat(1500) }));
    assert!(wide[0].1.ends_with("… 500 more characters"));
}
