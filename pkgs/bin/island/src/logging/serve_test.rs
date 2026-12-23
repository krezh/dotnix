use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    sync::mpsc,
    thread,
    time::Duration,
};

use super::{HUB, serve_client};
use crate::logging::twins::tests::entry;

#[test]
fn hanging_up_releases_the_client_at_once() {
    let (mut client, server) = UnixStream::pair().unwrap();
    let id = u64::MAX;
    let (done_tx, done_rx) = mpsc::channel();
    thread::spawn(move || {
        serve_client(server, id);
        let _ = done_tx.send(());
    });

    writeln!(
        client,
        r#"{{"Watch":{{"raise":{{}},"backlog":false,"follow":true}}}}"#
    )
    .unwrap();
    while !HUB.has(id) {
        thread::sleep(Duration::from_millis(1));
    }
    HUB.publish(entry("INFO", "test", "hello"));
    let mut lines = BufReader::new(client.try_clone().unwrap()).lines();
    assert!(lines.any(|line| line.unwrap().contains("hello")));

    drop(lines);
    drop(client);
    assert!(done_rx.recv_timeout(Duration::from_millis(100)).is_ok());
    assert!(!HUB.has(id));
}

#[test]
fn asking_for_the_levels_is_answered() {
    let (mut client, server) = UnixStream::pair().unwrap();
    thread::spawn(move || serve_client(server, u64::MAX - 1));
    writeln!(client, "\"Levels\"").unwrap();
    let mut line = String::new();
    BufReader::new(client).read_line(&mut line).unwrap();
    assert!(line.starts_with(r#"{"Ok":"#), "{line}");
}
