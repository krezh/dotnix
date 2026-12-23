use super::*;
use crate::logging::twins::tests::entry;

const DAY: i64 = 24 * 60 * 60 * 1_000_000;

fn shown(look: Look, live: bool, entries: Vec<(Entry, bool)>) -> String {
    let mut printer = Printer::new(Vec::new(), look);
    if live {
        printer.go_live().unwrap();
    }
    for (entry, wanted) in entries {
        printer.show(entry, wanted).unwrap();
    }
    printer.flush().unwrap();
    String::from_utf8(printer.out).unwrap()
}

fn at(mut entry: Entry, time: i64) -> Entry {
    entry.time = time;
    entry
}

const TERMINAL: Look = Look::Terminal { colour: false };

#[test]
fn repeats_fold_into_one_line() {
    let checked = || entry("INFO", "molt", "checked");
    let entries = vec![
        (at(checked(), DAY), true),
        (at(checked(), DAY + 1_000_000), true),
        (at(checked(), DAY + 2_000_000), true),
        (at(entry("INFO", "molt", "built"), DAY + 3_000_000), true),
    ];
    let text = shown(TERMINAL, false, entries.clone());
    assert_eq!(text.matches("checked").count(), 1, "{text}");
    assert!(text.contains("×3 until "), "{text}");
    let text = shown(TERMINAL, true, entries.clone());
    assert_eq!(text.matches("checked").count(), 2, "{text}");
    assert!(text.contains("×2 more"), "{text}");
    let text = shown(Look::Plain, false, entries);
    assert_eq!(text.lines().count(), 4, "{text}");
}

#[test]
fn a_new_day_and_a_restart_are_marked() {
    let text = shown(
        TERMINAL,
        false,
        vec![
            (at(entry("INFO", "a", "first"), DAY), true),
            (at(entry("INFO", "island", "starting"), 3 * DAY), false),
            (at(entry("WARN", "a", "second"), 3 * DAY + 1), true),
        ],
    );
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 6, "{text}");
    assert!(lines[0].contains("1970"), "{text}");
    assert!(lines[4].contains("island started"), "{text}");
    assert!(lines[5].contains("second"), "{text}");
}

#[test]
fn a_restart_nothing_came_after_stays_out_of_what_was_asked() {
    let start = entry("INFO", "island", "starting");
    assert_eq!(shown(TERMINAL, false, vec![(start, false)]), "");
}

#[test]
fn json_keeps_every_entry_whole() {
    let mut launched = entry("INFO", "launch", "launched");
    launched.fields.push(("app".to_owned(), "Zen".to_owned()));
    let text = shown(Look::Json, false, vec![(launched, true)]);
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["level"], "info");
    assert_eq!(value["fields"]["app"], "Zen");
}

#[test]
fn a_restart_says_whether_the_build_is_new() {
    let start = |boot: &str, exe: &str| Entry {
        run: Some((boot.to_owned(), exe.to_owned())),
        ..entry("INFO", "island", "starting")
    };
    let first = start("a", "/1");
    assert_eq!(how_started(None, &first), "island started");
    assert_eq!(how_started(Some(&first), &first), "island restarted");
    assert_eq!(
        how_started(Some(&first), &start("a", "/2")),
        "island restarted with a new build"
    );
    assert_eq!(
        how_started(Some(&first), &start("b", "/2")),
        "island started"
    );
}
