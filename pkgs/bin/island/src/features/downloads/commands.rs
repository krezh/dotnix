use futures::channel::oneshot;

use super::{
    runtime::{Downloads, Request},
    state::{State, link},
};
use crate::{
    cli::{self, Client, Line},
    control::{self, Command, Group, Reply, Row, Shown, Takes},
};

const DOWNLOAD: &str = "download";

pub const CONTROLS: &[Command] = &[Command {
    name: DOWNLOAD,
    about: "Download a file into the downloads folder",
    group: Group::System,
    takes: Takes::Word("link"),
    examples: &["island ctl download https://example.com/file.iso"],
}];

pub const CLIENT: Client = Client {
    name: DOWNLOAD,
    about: "Download a file into the downloads folder",
    value: "link",
    values: &[],
    note: Some("Takes several links too. Each starts with https://, http:// or sftp://."),
    for_programs: false,
};

pub fn status(state: &State) -> Vec<Row> {
    if !state.enabled {
        return Vec::new();
    }
    let text = match state.summary() {
        none if none.is_empty() => "none active".to_owned(),
        summary => summary,
    };
    vec![Row::new("Downloads", Shown::Text(text))]
}

/// Hands each link to the running island. Exits with 1 when any could not be started.
pub fn client(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        cli::print_help(Some(DOWNLOAD));
        return 0;
    }
    if args.is_empty() {
        let mistake = cli::Mistake::new(
            Line::new()
                .push(cli::Tone::Command, "island download")
                .plain(" needs a link"),
        );
        cli::print_error(&mistake.see_help("island download").lines());
        return 2;
    }
    let sent = args
        .iter()
        .map(|link| control::run(vec![DOWNLOAD.to_owned(), "--".to_owned(), link.clone()]));
    sent.max().unwrap_or(0)
}

impl Downloads {
    pub(super) fn handle(&self, state: &State, args: &[&str]) -> Reply {
        let [_, typed] = args else {
            return Reply::Now(Default::default());
        };
        let (send, answer) = oneshot::channel();
        if !state.enabled {
            let _ = send.send(Err("Downloads are not set up".to_owned()));
            return Reply::Later(answer);
        }
        match link(typed) {
            Ok(link) => self.request(Request::Add(link, Some(send))),
            Err(wanted) => {
                let _ = send.send(Err(format!("Cannot download {typed}: {wanted}")));
            }
        }
        Reply::Later(answer)
    }
}
