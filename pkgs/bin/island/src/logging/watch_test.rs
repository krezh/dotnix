use std::{sync::mpsc, thread, time::Duration};

use super::*;
use crate::{
    cli::LEVELS,
    logging::{twins::tests::entry, words},
};

fn want(line: &str) -> Want {
    let words: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
    let mut want = Want::default();
    want.add(words::read(&words, LEVELS).unwrap());
    want
}

fn at(time: i64, level: &str, module: &str, message: &str) -> Entry {
    Entry {
        time,
        ..entry(level, module, message)
    }
}

#[test]
fn backlog_entries_do_not_hide_a_matching_live_entry() {
    let want = want("audio");
    let first = at(1_000_000, "INFO", "audio", "muted");
    let entries = merge([], [first], i64::MIN, &want, Some(50));
    let mut twins = Twins::default();
    for (source, entry) in entries {
        twins.is_new(source, &entry);
    }
    let live = at(1_100_000, "INFO", "audio", "muted");
    assert!(twins.is_new(From::Island, &live));
    assert!(!twins.is_new(
        From::Journal,
        &at(1_000_050, "INFO", "audio", "muted")
    ));
}

#[test]
fn entries_in_both_sources_show_once() {
    let want = want("audio");
    let first = at(1_000_000, "INFO", "audio", "first");
    let second = at(1_000_500, "INFO", "audio", "second");
    let twin = at(1_000_600, "INFO", "audio", "second");
    let entries = merge([first, second], [twin], i64::MIN, &want, Some(2));
    let messages: Vec<&str> = entries
        .iter()
        .map(|(_, entry)| entry.message.as_str())
        .collect();
    assert_eq!(messages, ["first", "second"]);
}

#[test]
fn merged_line_limit_counts_only_wanted_entries() {
    let want = want("audio");
    let backlog = [
        at(1, "INFO", "audio", "older"),
        at(2, "INFO", "audio", "wanted"),
        at(3, "INFO", "island", "starting"),
    ];
    let entries = merge([], backlog, i64::MIN, &want, Some(1));
    let messages: Vec<&str> = entries
        .iter()
        .map(|(_, entry)| entry.message.as_str())
        .collect();
    assert_eq!(messages, ["wanted", "starting"]);
}

#[test]
fn replaying_backlog_advances_latest() {
    let (to, received) = mpsc::channel();
    let backlog = [
        at(10, "INFO", "audio", "one"),
        at(20, "INFO", "audio", "two"),
    ];
    let mut latest = 5;
    assert!(replay(backlog.clone(), &mut latest, &to));
    assert_eq!(latest, 20);
    assert!(replay(backlog, &mut latest, &to));
    drop(to);
    let messages: Vec<String> = received
        .into_iter()
        .map(|(_, entry)| entry.message)
        .collect();
    assert_eq!(messages, ["one", "two"]);
}

#[test]
fn held_repeats_flush_even_while_unwanted_entries_arrive() {
    let want = want("audio");
    let (to, arriving) = mpsc::channel();
    let sender = thread::spawn(move || {
        to.send((From::Island, at(1_000_000, "INFO", "audio", "muted")))
            .unwrap();
        to.send((From::Island, at(1_000_100, "INFO", "audio", "muted")))
            .unwrap();
        for index in 0..8 {
            thread::sleep(Duration::from_millis(15));
            to.send((
                From::Island,
                at(1_000_200 + index * 15_000, "INFO", "tray", "tick"),
            ))
            .unwrap();
        }
    });
    let mut out = Vec::new();
    let mut printer = Printer::new(&mut out, Look::Terminal { colour: false });
    printer.go_live().unwrap();
    let mut twins = Twins::default();
    follow_live(
        &arriving,
        &want,
        &mut twins,
        &mut printer,
        Duration::from_millis(40),
    );
    sender.join().unwrap();
    let shown = String::from_utf8(out).unwrap();
    assert!(shown.contains("×1 more"), "{shown}");
}

#[test]
fn repeats_that_keep_coming_are_counted_together() {
    let want = want("audio");
    let (to, arriving) = mpsc::channel();
    let sender = thread::spawn(move || {
        for index in 0..8 {
            to.send((
                From::Island,
                at(1_000_000 + index * 15_000, "INFO", "audio", "muted"),
            ))
            .unwrap();
            thread::sleep(Duration::from_millis(100));
        }
        thread::sleep(Duration::from_millis(700));
    });
    let mut out = Vec::new();
    let mut printer = Printer::new(&mut out, Look::Terminal { colour: false });
    printer.go_live().unwrap();
    let mut twins = Twins::default();
    follow_live(
        &arriving,
        &want,
        &mut twins,
        &mut printer,
        Duration::from_millis(500),
    );
    sender.join().unwrap();
    let shown = String::from_utf8(out).unwrap();
    assert_eq!(shown.matches(" more").count(), 1, "{shown}");
    assert!(shown.contains("×7 more"), "{shown}");
}
