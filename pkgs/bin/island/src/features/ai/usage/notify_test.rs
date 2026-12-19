use std::sync::Arc;

use serde_json::{Value, json};

use super::Posted;
use crate::features::ai::{
    providers::claude::hook::{self, Hook, parse},
    sessions::alerts::notice,
    state::State,
};

fn hook(event: &str, extra: Value) -> Hook {
    let mut value = json!({"session_id": "s1", "cwd": "/home/krezh/dotnix"});
    value
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    parse(event, &value.to_string()).unwrap()
}

fn told(state: &mut State, posted: &mut Posted, event: &str, extra: Value) {
    let told = hook(event, extra);
    posted.send(notice(state, &told).into_iter().collect());
    hook::apply(Arc::make_mut(&mut state.sessions), &told, 0);
    posted.keep(state);
}

fn keys(posted: &Posted) -> Vec<&str> {
    posted.keys.iter().map(|(key, _)| key.as_str()).collect()
}

#[test]
fn a_finished_notice_stays_until_the_next_prompt() {
    let mut state = State::default();
    let mut posted = Posted::default();
    told(
        &mut state,
        &mut posted,
        "UserPromptSubmit",
        json!({"prompt": "hi"}),
    );
    told(
        &mut state,
        &mut posted,
        "Stop",
        json!({"last_assistant_message": "Done."}),
    );
    assert_eq!(keys(&posted), ["finished s1"]);
    told(
        &mut state,
        &mut posted,
        "Notification",
        json!({"notification_type": "idle_prompt", "message": "waiting"}),
    );
    assert_eq!(keys(&posted), ["finished s1"]);
    told(
        &mut state,
        &mut posted,
        "UserPromptSubmit",
        json!({"prompt": "more"}),
    );
    assert!(keys(&posted).is_empty());
}

#[test]
fn a_notice_goes_with_its_session() {
    let mut state = State::default();
    let mut posted = Posted::default();
    told(
        &mut state,
        &mut posted,
        "Stop",
        json!({"last_assistant_message": "Done."}),
    );
    told(&mut state, &mut posted, "SessionEnd", json!({}));
    assert!(keys(&posted).is_empty());
}

#[test]
fn a_needs_you_notice_goes_once_the_session_carries_on() {
    let mut state = State::default();
    let mut posted = Posted::default();
    told(
        &mut state,
        &mut posted,
        "PreToolUse",
        json!({"tool_name": "Bash", "tool_input": {"command": "ls"}}),
    );
    told(
        &mut state,
        &mut posted,
        "Notification",
        json!({"notification_type": "elicitation_dialog", "message": "Claude needs your input"}),
    );
    assert_eq!(keys(&posted), ["needs s1"]);
    told(
        &mut state,
        &mut posted,
        "PostToolUse",
        json!({"tool_name": "Bash", "tool_input": {"command": "ls"}, "tool_response": {}}),
    );
    assert!(keys(&posted).is_empty());
}

#[test]
fn usage_notices_are_left_to_replace_themselves() {
    let state = State::default();
    let mut posted = Posted::default();
    posted
        .keys
        .push(("quota Claude · Max · 5h".to_owned(), None));
    posted.keep(&state);
    assert_eq!(keys(&posted), ["quota Claude · Max · 5h"]);
}
