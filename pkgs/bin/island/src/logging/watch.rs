use std::{
    io::{self, BufRead, BufReader, IsTerminal, Read},
    os::unix::net::UnixStream,
    sync::mpsc::{self, RecvTimeoutError, Sender},
    thread,
    time::Duration,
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
            for entry in backlog {
                if entry.time > latest && to.send((From::Island, entry)).is_err() {
                    return;
                }
            }
            link = Some(reader);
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
    let mut past = match (usable, &island) {
        (true, _) => journal::past(&request.range, &request.want, request.lines)?,
        (false, Ok(_)) => journal::Past::default(),
        (false, Err(mistake)) => return Err(mistake.clone()),
    };
    let (backlog, link, trouble) = match island {
        Ok((backlog, link)) => (backlog, Some(link), None),
        Err(mistake) => (Vec::new(), None, Some(mistake)),
    };
    let from = ranged.and_then(|since| since.micros).unwrap_or(i64::MIN);
    let merged = !backlog.is_empty();
    past.entries.extend(
        backlog
            .into_iter()
            .filter(|entry| entry.time >= from)
            .filter(|entry| request.want.wants(entry) || entry.is_start()),
    );
    if merged {
        past.entries
            .make_contiguous()
            .sort_by_key(|entry| entry.time);
        if let Some(most) = request.lines {
            let extra = past.entries.len().saturating_sub(most);
            past.entries.drain(..extra);
        }
    }

    let mut printer = Printer::new(io::stdout().lock(), look(request.json));
    let mut twins = Twins::default();
    for entry in past.entries {
        twins.is_new(From::Journal, &entry);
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
    loop {
        let arrived = if printer.holds() {
            arriving.recv_timeout(SETTLED)
        } else {
            arriving.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        let shown = match arrived {
            Ok((from, entry)) => {
                if !twins.is_new(from, &entry) {
                    continue;
                }
                let wanted = request.want.wants(&entry);
                printer.show(entry, wanted)
            }
            Err(RecvTimeoutError::Timeout) => printer.flush(),
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        if shown.is_err() {
            return Ok(());
        }
    }
}
