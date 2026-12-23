use std::{
    collections::VecDeque,
    env,
    io::{BufRead, BufReader, Read},
    process::{Child, ChildStdout, Command, Stdio},
};

use serde_json::{Map, Value};

use crate::{cli::Mistake, profile};

use super::{entry::Entry, want::Want, when::Since, wire::plain};

const PROGRAM: &str = "journalctl";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Range {
    pub since: Option<Since>,
    pub boot: Option<String>,
}

#[derive(Default)]
pub struct Past {
    pub entries: VecDeque<Entry>,
    pub cursor: Option<String>,
}

pub fn usable() -> bool {
    !profile::preview()
        && env::var_os("PATH")
            .is_some_and(|path| env::split_paths(&path).any(|dir| dir.join(PROGRAM).is_file()))
}

fn journalctl() -> Command {
    let mut command = Command::new(PROGRAM);
    command
        .args(["--output=json", "--all", "--quiet", "--no-pager"])
        .args(["SYSLOG_IDENTIFIER=island", "+", "USER_UNIT=island.service"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    command
}

fn cannot(error: impl std::fmt::Display) -> Mistake {
    plain(format!("Cannot read the journal: {error}"))
}

fn record(line: &str) -> Option<Map<String, Value>> {
    serde_json::from_str(line).ok()
}

pub fn past(range: &Range, want: &Want, most: Option<usize>) -> Result<Past, Mistake> {
    let mut command = journalctl();
    command.arg("--reverse").stderr(Stdio::piped());
    if let Some(since) = &range.since {
        command.arg(format!("--since={}", since.text));
    }
    if let Some(boot) = &range.boot {
        command.arg(format!("--boot={boot}"));
    }
    let mut child = command.spawn().map_err(cannot)?;
    let stdout = child.stdout.take().ok_or_else(|| cannot("no output"))?;
    let mut past = Past::default();
    let mut found = 0;
    let mut whole = true;
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        let Some(record) = record(&line) else {
            continue;
        };
        if past.cursor.is_none() {
            past.cursor = record
                .get("__CURSOR")
                .and_then(Value::as_str)
                .map(str::to_owned);
        }
        if most.is_some_and(|most| found >= most) {
            whole = false;
            break;
        }
        let Some(entry) = Entry::from_journal(&record) else {
            continue;
        };
        let wanted = want.wants(&entry);
        if wanted || entry.is_start() {
            found += usize::from(wanted);
            past.entries.push_front(entry);
        }
    }
    if !whole {
        let _ = child.kill();
        let _ = child.wait();
        return Ok(past);
    }
    let mut trouble = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        let _ = stderr.read_to_string(&mut trouble);
    }
    let ended = child.wait().map_err(cannot)?;
    match trouble.lines().next() {
        Some(trouble) if !ended.success() => Err(cannot(trouble)),
        _ => Ok(past),
    }
}

pub struct Following(Child);

impl Drop for Following {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn follow(cursor: Option<&str>) -> Result<(Following, ChildStdout), Mistake> {
    let mut command = journalctl();
    command.arg("--follow").stderr(Stdio::null());
    match cursor {
        Some(cursor) => command
            .arg("--no-tail")
            .arg(format!("--after-cursor={cursor}")),
        None => command.arg("--lines=0"),
    };
    let mut child = command.spawn().map_err(cannot)?;
    let stdout = child.stdout.take().ok_or_else(|| cannot("no output"))?;
    Ok((Following(child), stdout))
}

pub fn entries(stdout: ChildStdout) -> impl Iterator<Item = Entry> {
    BufReader::new(stdout)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| Entry::from_journal(&record(&line)?))
}
