use std::{
    fs,
    sync::mpsc::{self, Receiver},
};

use super::*;
use crate::testing::scratch;

const SOON: Duration = Duration::from_secs(5);

fn shell(script: &str, input: &str) -> (Running, Receiver<Said>) {
    let (sender, said) = mpsc::channel();
    let args = ["-c".to_owned(), script.to_owned()];
    let running = start("sh", &args, input, move |news| {
        let _ = sender.send(news);
    })
    .unwrap();
    (running, said)
}

fn line(text: &str) -> Said {
    Said::Line(text.to_owned())
}

#[test]
fn each_line_is_told_and_then_the_end() {
    let (_running, said) = shell("read a; printf \"$a\\rtwo\\n\\nthree\"; exit 7", "one\n");
    let all: Vec<Said> = said.iter().collect();
    assert_eq!(
        all,
        [
            line("one"),
            line("two"),
            line("three"),
            Said::Ended(Some(7))
        ]
    );
}

#[test]
fn a_line_is_told_while_it_still_runs_and_stopping_lets_it_finish_up() {
    let (running, said) = shell(
        "trap 'echo saved; exit 0' TERM; echo ready; while :; do sleep 0.02; done",
        "",
    );
    assert_eq!(said.recv_timeout(SOON), Ok(line("ready")));
    running.stop();
    assert_eq!(said.recv_timeout(SOON), Ok(line("saved")));
    assert_eq!(said.recv_timeout(SOON), Ok(Said::Ended(Some(0))));
}

#[test]
fn letting_go_of_it_stops_it() {
    let (running, said) = shell("echo ready; exec sleep 60", "");
    assert_eq!(said.recv_timeout(SOON), Ok(line("ready")));
    drop(running);
    assert_eq!(said.recv_timeout(SOON), Ok(Said::Ended(None)));
}

#[test]
fn what_it_leaves_behind_ends_with_it() {
    let pid_file = scratch("running-left").join("pid");
    let script = format!("sleep 60 & echo $! > {}; exit 3", pid_file.display());
    let (_running, said) = shell(&script, "");
    assert_eq!(said.recv_timeout(SOON), Ok(Said::Ended(Some(3))));
    let pid = fs::read_to_string(&pid_file).unwrap();
    let status = fs::read_to_string(format!("/proc/{}/status", pid.trim()));
    assert!(status.map_or(true, |status| status.contains("State:\tZ")));
}

#[test]
fn a_line_without_end_is_not_kept() {
    let mut lines = Lines::default();
    let mut told = Vec::new();
    lines.take(&vec![b'x'; LINE_MOST + 1], |line| told.push(line));
    lines.take(b"x\nnext\n", |line| told.push(line));
    assert_eq!(told, ["next"]);
}

#[test]
fn a_program_that_is_not_there_says_so() {
    let missing = start("island-no-such-program", &[], "", |_| {});
    assert!(missing.is_err_and(|error| error.starts_with("island-no-such-program did not start")));
}
