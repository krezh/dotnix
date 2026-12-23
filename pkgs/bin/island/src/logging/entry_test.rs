use serde_json::json;

use super::*;

fn read(record: Value) -> Entry {
    Entry::from_journal(record.as_object().unwrap()).unwrap()
}

#[test]
fn a_journal_record_reads_as_the_entry_it_was() {
    let entry = read(json!({
        "__REALTIME_TIMESTAMP": "2000",
        "_SOURCE_REALTIME_TIMESTAMP": "1000",
        "PRIORITY": "5",
        "TARGET": "island::features::molt::runtime",
        "MESSAGE": "update check finished",
        "F_INCOMING": "20",
        "F_AGAIN": ["1", "2"],
        "CODE_LINE": "627",
        "_PID": "42",
    }));
    assert_eq!(
        entry,
        Entry {
            time: 1000,
            level: "INFO".to_owned(),
            module: "molt::runtime".to_owned(),
            message: "update check finished".to_owned(),
            fields: vec![
                ("again".to_owned(), "1".to_owned()),
                ("incoming".to_owned(), "20".to_owned()),
            ],
            pid: 42,
            run: None,
        }
    );
}

#[test]
fn a_dependency_is_named_and_not_the_log_it_came_through() {
    let entry = read(json!({
        "__REALTIME_TIMESTAMP": "1",
        "PRIORITY": "4",
        "TARGET": "log",
        "F_LOG_TARGET": "tiny_skia::painter",
        "F_LOG_LINE": "231",
        "MESSAGE": "empty",
    }));
    assert_eq!(entry.module, "tiny_skia::painter");
    assert!(entry.fields.is_empty());
}

#[test]
fn plain_output_and_messages_sent_as_bytes_are_kept() {
    let entry = read(json!({
        "__REALTIME_TIMESTAMP": "1",
        "PRIORITY": "6",
        "MESSAGE": [104, 105, 27],
    }));
    assert_eq!(entry.level(), Level::INFO);
    assert_eq!(entry.module, "output");
    assert_eq!(entry.message, "hi\u{1b}");
}

#[test]
fn a_name_covers_what_is_inside_it_and_nothing_that_only_starts_alike() {
    assert!(within("ai::chat", "ai"));
    assert!(within("ai", "ai"));
    assert!(!within("airplane", "ai"));
}

#[test]
fn systemd_tells_how_island_ended_and_nothing_else() {
    let ended = |id: &str, code: &str, message: &str| {
        let record = json!({
            "__REALTIME_TIMESTAMP": "1",
            "PRIORITY": "5",
            "SYSLOG_IDENTIFIER": "systemd",
            "MESSAGE_ID": id,
            "EXIT_CODE": code,
            "MESSAGE": format!("island.service: Main process exited, {message}"),
        });
        Entry::from_journal(record.as_object().unwrap()).map(|entry| {
            (
                entry.level.clone(),
                entry.message.clone(),
                entry.fields[0].1.clone(),
            )
        })
    };
    let told = |message: &str, value: &str| {
        Some(("ERROR".to_owned(), message.to_owned(), value.to_owned()))
    };
    assert_eq!(
        ended(PROCESS_EXITED, "exited", "code=exited, status=1/FAILURE"),
        told("island stopped with an error", "1")
    );
    assert_eq!(
        ended(PROCESS_EXITED, "dumped", "code=dumped, status=11/SEGV"),
        told("island crashed", "SEGV")
    );
    assert_eq!(
        ended(PROCESS_EXITED, "killed", "code=killed, status=9/KILL"),
        told("island was killed", "KILL")
    );
    assert_eq!(ended("39f53479d3a045ac8e11786248231fbf", "", ""), None);
}
