use std::{
    io::{self, BufRead, BufReader, IsTerminal, Read},
    os::unix::net::UnixStream,
    sync::mpsc::{self, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

use crate::cli::{self, Mistake, Tone};

use super::{
    entry::Entry,
    journal::{self, Range},
    show::{Look, Printer},
    twins::{From, Twins},
    want::Want,
    wire::{self, Ask, Greeting, Watch, plain},
};

const RETRY: Duration = Duration::from_millis(500);
const SETTLED: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub want: Want,
    pub range: Range,
    pub lines: Option<usize>,
    pub follow: bool,
    pub json: bool,
}

type Island = (Vec<Entry>, BufReader<UnixStream>);

fn reach(ask: &Ask) -> Result<Island, Mistake> {
    let (greeting, mut reader) = wire::ask::<Greeting>(ask)?;
    let backlog = reader
        .by_ref()
        .lines()
        .take(greeting.backlog)
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(&line).ok())
        .collect();
    Ok((backlog, reader))
}

fn replay(
    backlog: impl IntoIterator<Item = Entry>,
    latest: &mut i64,
    to: &Sender<(From, Entry)>,
) -> bool {
    for entry in backlog {
        if entry.time > *latest {
            *latest = entry.time;
            if to.send((From::Island, entry)).is_err() {
                return false;
            }
        }
    }
    true
}

fn listen(mut link: Option<BufReader<UnixStream>>, ask: &Ask, to: &Sender<(From, Entry)>) {
    let mut latest = chrono::Utc::now().timestamp_micros();
    loop {
        if let Some(reader) = link.take() {
            for line in reader.lines().map_while(Result::ok) {
                let Ok(entry) = serde_json::from_str::<Entry>(&line) else {
                    continue;
                };
                latest = latest.max(entry.time);
                if to.send((From::Island, entry)).is_err() {
                    return;
                }
            }
        }
        thread::sleep(RETRY);
        if let Ok((backlog, reader)) = reach(ask) {
            if !replay(backlog, &mut latest, to) {
                return;
            }
            link = Some(reader);
        }
    }
}

fn merge(
    journal: impl IntoIterator<Item = Entry>,
    backlog: impl IntoIterator<Item = Entry>,
    from: i64,
    want: &Want,
    most: Option<usize>,
) -> Vec<(From, Entry)> {
    let mut all: Vec<(From, Entry)> = journal
        .into_iter()
        .map(|entry| (From::Journal, entry))
        .collect();
    let before = all.len();
    all.extend(
        backlog
            .into_iter()
            .filter(|entry| entry.time >= from)
            .filter(|entry| want.wants(entry) || entry.is_start())
            .map(|entry| (From::Island, entry)),
    );
    if all.len() > before {
        all.sort_by_key(|(_, entry)| entry.time);
        let mut seen = Twins::default();
        all.retain(|(source, entry)| seen.is_new(*source, entry));
        if let Some(most) = most {
            let mut kept = 0;
            let mut start = all.len();
            for (index, (_, entry)) in all.iter().enumerate().rev() {
                if want.wants(entry) {
                    if kept == most {
                        break;
                    }
                    kept += 1;
                    start = index;
                } else if kept < most {
                    start = index;
                }
            }
            all.drain(..start);
        }
    }
    all
}

fn follow_live<W: io::Write>(
    arriving: &mpsc::Receiver<(From, Entry)>,
    want: &Want,
    twins: &mut Twins,
    printer: &mut Printer<W>,
    settled: Duration,
) {
    let mut flush_at: Option<Instant> = None;
    loop {
        let arrived = match flush_at {
            Some(deadline) => {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    Err(RecvTimeoutError::Timeout)
                } else {
                    arriving.recv_timeout(left)
                }
            }
            None => arriving.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let shown = match arrived {
            Ok((from, entry)) => {
                if !twins.is_new(from, &entry) {
                    continue;
                }
                let wanted = want.wants(&entry);
                let result = printer.show(entry, wanted);
                if !printer.holds() {
                    flush_at = None;
                } else if wanted || flush_at.is_none() {
                    flush_at = Some(Instant::now() + settled);
                }
                result
            }
            Err(RecvTimeoutError::Timeout) => {
                flush_at = None;
                printer.flush()
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if shown.is_err() {
            return;
        }
    }
}

fn look(json: bool) -> Look {
    if json {
        Look::Json
    } else if io::stdout().is_terminal() {
        Look::Terminal {
            colour: cli::colour(false),
        }
    } else {
        Look::Plain
    }
}

pub fn watch(request: &Request) -> Result<(), Mistake> {
    let usable = journal::usable();
    let ranged = request.range.since.as_ref();
    if !usable
        && (request.range.boot.is_some() || ranged.is_some_and(|since| since.micros.is_none()))
    {
        return Err(plain("Cannot look that far back without the journal"));
    }
    let ask = Ask::Watch(Watch {
        raise: request.want.raises(),
        backlog: !usable,
        follow: request.follow,
    });
    let current = request.range.boot.is_none() || request.follow;
    let island = if current {
        reach(&ask)
    } else {
        Err(cli::not_running())
    };
    let past = match (usable, &island) {
        (true, _) => journal::past(&request.range, &request.want, request.lines)?,
        (false, Ok(_)) => journal::Past::default(),
        (false, Err(mistake)) => return Err(mistake.clone()),
    };
    let (backlog, link, trouble) = match island {
        Ok((backlog, link)) => (backlog, Some(link), None),
        Err(mistake) => (Vec::new(), None, Some(mistake)),
    };
    let from = ranged.and_then(|since| since.micros).unwrap_or(i64::MIN);
    let entries = merge(past.entries, backlog, from, &request.want, request.lines);

    let mut printer = Printer::new(io::stdout().lock(), look(request.json));
    let mut twins = Twins::default();
    for (source, entry) in entries {
        twins.is_new(source, &entry);
        let wanted = request.want.wants(&entry);
        if printer.show(entry, wanted).is_err() {
            return Ok(());
        }
    }
    if printer.go_live().is_err() || !request.follow {
        return Ok(());
    }
    if let Some(trouble) = trouble {
        cli::print_error(&[trouble
            .what
            .push(Tone::Faint, "; new entries show once it starts")]);
    }

    let (to, arriving) = mpsc::channel();
    let following = usable
        .then(|| journal::follow(past.cursor.as_deref()))
        .transpose()?;
    let _following = following.map(|(following, stdout)| {
        let to = to.clone();
        thread::spawn(move || {
            for entry in journal::entries(stdout) {
                if to.send((From::Journal, entry)).is_err() {
                    return;
                }
            }
        });
        following
    });
    thread::spawn(move || listen(link, &ask, &to));
    follow_live(&arriving, &request.want, &mut twins, &mut printer, SETTLED);
    Ok(())
}

#[cfg(test)]
#[path = "watch_test.rs"]
mod tests;
