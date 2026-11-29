use std::sync::Arc;

use super::{Chat, Conversation, Line, Steps, Streamed};

fn asked(chat: &mut Chat, text: &str) {
    chat.lines.push(Arc::new(Line {
        steps: Steps::default(),
        mine: true,
        text: text.to_owned(),
        model: 0,
        effort: 0,
        at: 0,
        took_ms: None,
        stopped: false,
    }));
    chat.busy = true;
}

#[test]
fn one_process_answers_one_question_after_another() {
    let mut conversation = Conversation::default();
    let mut chat = Chat::default();
    asked(&mut chat, "one?");
    for streamed in [
        Streamed::Session("s".to_owned()),
        Streamed::Text("one".to_owned()),
        Streamed::Done(Ok(())),
    ] {
        assert!(conversation.streamed(&mut chat, 0, streamed));
    }
    assert!(!chat.busy);
    asked(&mut chat, "two?");
    for streamed in [
        Streamed::Session("s".to_owned()),
        Streamed::Text("two".to_owned()),
        Streamed::Done(Ok(())),
    ] {
        assert!(conversation.streamed(&mut chat, 0, streamed));
    }
    let texts: Vec<_> = chat.lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, ["one?", "one", "two?", "two"]);
    assert!(!chat.busy);
    assert!(chat.lines[3].took_ms.is_some());
}

#[test]
fn stopping_keeps_what_was_written_and_ignores_the_rest() {
    let mut conversation = Conversation::default();
    let mut chat = Chat::default();
    asked(&mut chat, "one?");
    assert!(conversation.streamed(&mut chat, 0, Streamed::Text("half".to_owned())));
    conversation.stop(&mut chat);
    assert!(!chat.busy);
    assert!(!conversation.streamed(&mut chat, 0, Streamed::Text(" more".to_owned())));
    assert!(!conversation.streamed(&mut chat, 0, Streamed::Done(Ok(()))));
    let last = chat.lines.last().unwrap();
    assert_eq!(last.text, "half");
    assert!(last.stopped);
}

#[test]
fn an_edit_carries_the_turns_before_it() {
    let mut chat = Chat::default();
    asked(&mut chat, "one?");
    let mut conversation = Conversation::default();
    conversation.streamed(&mut chat, 0, Streamed::Text("one".to_owned()));
    conversation.streamed(&mut chat, 0, Streamed::Done(Ok(())));
    let carried = super::carried(&chat.lines, "two?");
    assert!(carried.starts_with("This carries on from an earlier conversation"));
    assert!(carried.contains("<user>\none?\n</user>\n<assistant>\none\n</assistant>\n"));
    assert!(carried.ends_with("</conversation>\n\ntwo?"));
    assert_eq!(super::carried(&[], "two?"), "two?");
}

#[test]
fn every_tool_is_named_in_words() {
    assert_eq!(super::activity("WebSearch"), "searching the web");
    assert_eq!(super::activity("web_fetch"), "reading a page");
    assert_eq!(super::activity("TodoWrite"), "using todo write");
    assert_eq!(
        super::activity("mcp__island__media_play"),
        "using media play"
    );
    assert_eq!(super::activity("__"), "using a tool");
}

#[test]
fn what_an_ended_process_still_sends_is_ignored() {
    let mut conversation = Conversation::default();
    let mut chat = Chat::default();
    asked(&mut chat, "one?");
    conversation.clear(&mut chat);
    assert!(!conversation.streamed(&mut chat, 0, Streamed::Text("late".to_owned())));
    assert!(chat.lines.is_empty());
}
