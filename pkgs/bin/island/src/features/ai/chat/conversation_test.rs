use std::sync::Arc;

use super::{
    Backend, Chat, Conversation, Line, Outcome, Programs, Steps, Streamed, model, model_backend,
    model_index,
};
use crate::features::ai::{
    providers::{agy::settings::AgySettings, claude::settings::ClaudeSettings},
    sessions::session::Question,
};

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
        asked: Vec::new(),
        waited_ms: 0,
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
    assert_eq!(super::activity("search_web"), "searching the web");
    assert_eq!(super::activity("web_fetch"), "reading a page");
    assert_eq!(super::activity("read_url_content"), "reading a page");
    assert_eq!(super::activity("TodoWrite"), "using todo write");
    assert_eq!(
        super::activity("mcp__island__media_play"),
        "using media play"
    );
    assert_eq!(super::activity("__"), "using a tool");
}

#[test]
fn read_url_content_counts_as_a_read_page() {
    let mut conversation = Conversation::default();
    let mut chat = Chat::default();
    asked(&mut chat, "check?");
    conversation.streamed(
        &mut chat,
        0,
        Streamed::Used("read_url_content".to_owned(), "https://x.org".to_owned()),
    );
    conversation.streamed(&mut chat, 0, Streamed::Text("done".to_owned()));
    assert_eq!(chat.lines.last().unwrap().steps.read, 1);
}

#[test]
fn model_aliases_slugs_and_efforts_resolve() {
    let index = |alias| model_index(alias).unwrap();
    assert_eq!(model_backend(index("haiku")), Backend::Claude);
    assert_eq!(model_backend(index("hydrogen")), Backend::Agy);
    assert_eq!(index("gemini-4-neon"), index("neon"));
    assert_eq!(model(index("carbon")).efforts, 3);
    assert_eq!(model(index("hydrogen")).efforts, 4);
    assert_eq!(model(index("opus")).efforts, 5);
    assert_eq!(model_index("hal"), None);
}

#[test]
fn what_an_ended_process_still_sends_is_ignored() {
    let mut conversation = Conversation::default();
    let mut chat = Chat::default();
    let claude = ClaudeSettings::default();
    let agy = AgySettings::default();
    let programs = Programs {
        claude: &claude,
        agy: &agy,
    };
    asked(&mut chat, "one?");
    conversation.clear(&mut chat, programs);
    assert!(!conversation.streamed(&mut chat, 0, Streamed::Text("late".to_owned())));
    assert!(chat.lines.is_empty());
}

fn asks(id: &str) -> Streamed {
    Streamed::Asked {
        id: id.to_owned(),
        questions: Arc::new(vec![Question {
            header: "Where to".to_owned(),
            text: "Where?".to_owned(),
            multi: false,
            options: vec![("Disk".to_owned(), String::new())],
        }]),
        input: serde_json::json!({}),
    }
}

fn waiting(chat: &Chat) -> Option<&str> {
    chat.waiting().map(|asked| asked.id.as_str())
}

#[test]
fn a_question_waits_between_the_words_around_it() {
    let mut conversation = Conversation::default();
    let mut chat = Chat::default();
    asked(&mut chat, "one?");
    conversation.streamed(&mut chat, 0, Streamed::Text("before".to_owned()));
    conversation.streamed(&mut chat, 0, asks("q"));
    assert_eq!(waiting(&chat), Some("q"));
    assert!(
        !conversation.answer(&mut chat, "other", None),
        "another's answer"
    );
    assert!(conversation.answer(&mut chat, "q", Some(vec![vec!["Disk".to_owned()]])));
    assert_eq!(waiting(&chat), None);
    assert!(chat.busy, "the reply goes on");
    assert!(!conversation.answer(&mut chat, "q", None), "answered once");
    conversation.streamed(&mut chat, 0, Streamed::Paragraph);
    conversation.streamed(&mut chat, 0, Streamed::Text("after".to_owned()));
    conversation.streamed(&mut chat, 0, Streamed::Done(Ok(())));
    let line = chat.lines.last().unwrap();
    assert_eq!(line.asked[0].at, "before".len());
    assert_eq!(line.text, "before\n\nafter");
    assert_eq!(
        line.asked[0].outcome,
        Outcome::Answered(vec![vec!["Disk".to_owned()]])
    );
    let carried = super::carried(&chat.lines, "two?");
    assert!(
        carried.contains("before\n\n[Asked: Where? Answer: Disk]\n\nafter"),
        "{carried}"
    );
}

#[test]
fn a_question_before_any_words_still_gets_them_after() {
    for more in [
        Streamed::Text("after".to_owned()),
        Streamed::Whole("after".to_owned()),
    ] {
        let mut conversation = Conversation::default();
        let mut chat = Chat::default();
        asked(&mut chat, "one?");
        conversation.streamed(&mut chat, 0, asks("q"));
        assert_eq!(chat.lines.len(), 2);
        conversation.answer(&mut chat, "q", None);
        conversation.streamed(&mut chat, 0, more);
        assert_eq!(chat.lines.len(), 2);
        assert_eq!(chat.lines[1].text, "after");
        assert_eq!(chat.lines[1].asked[0].outcome, Outcome::Declined);
    }
}

#[test]
fn questions_asked_together_wait_their_turn() {
    let mut conversation = Conversation::default();
    let mut chat = Chat::default();
    asked(&mut chat, "one?");
    conversation.streamed(&mut chat, 0, asks("first"));
    conversation.streamed(&mut chat, 0, asks("second"));
    assert_eq!(waiting(&chat), Some("first"));
    conversation.answer(&mut chat, "first", None);
    assert_eq!(waiting(&chat), Some("second"));
}

#[test]
fn nothing_waits_once_the_reply_ends() {
    let ends: [fn(&mut Conversation, &mut Chat); 3] = [
        |conversation, chat| conversation.stop(chat),
        |conversation, chat| {
            conversation.streamed(chat, 0, Streamed::Done(Err("stopped".to_owned())));
        },
        |conversation, chat| {
            conversation.streamed(chat, 0, Streamed::Withdrawn("q".to_owned()));
        },
    ];
    for end in ends {
        let mut conversation = Conversation::default();
        let mut chat = Chat::default();
        asked(&mut chat, "one?");
        conversation.streamed(&mut chat, 0, asks("q"));
        end(&mut conversation, &mut chat);
        assert_eq!(waiting(&chat), None);
        assert_eq!(chat.lines[1].asked[0].outcome, Outcome::Unanswered);
        assert!(!conversation.answer(&mut chat, "q", None));
    }
}

#[test]
fn the_time_a_reply_took_leaves_out_the_wait_for_you() {
    let mut conversation = Conversation::default();
    let mut chat = Chat::default();
    asked(&mut chat, "one?");
    let now = crate::time::now_ms();
    Arc::make_mut(&mut chat.lines[0]).at = now - 60_000;
    conversation.streamed(&mut chat, 0, asks("q"));
    Arc::make_mut(&mut chat.lines[1]).asked[0].since = now - 50_000;
    conversation.answer(&mut chat, "q", None);
    conversation.streamed(&mut chat, 0, Streamed::Done(Ok(())));
    let took = chat.lines[1].took_ms.unwrap();
    assert!((10_000..12_000).contains(&took), "{took}");
}
