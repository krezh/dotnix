use super::model::Commit;
use crate::command::{self, OutputLimits};
use std::{
    process::{Command, Output},
    sync::atomic::AtomicBool,
    time::Duration,
};

pub(super) const NETWORK_TIMEOUT: Duration = Duration::from_secs(10 * 60);
pub(super) const COMMAND_TIMEOUT: Duration = Duration::from_secs(2 * 60);
const MAX_OUTPUT: usize = 1024 * 1024;

const FIELD: char = '\u{1f}';

/// Parses `id FIELD author FIELD unix-seconds FIELD summary` lines.
pub(super) fn parse_commits(value: &str, name: &str) -> Result<Vec<Commit>, String> {
    value
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut fields = line.splitn(4, FIELD);
            let (Some(id), Some(author), Some(time), Some(summary)) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                return Err(format!("{name} returned an invalid commit line"));
            };
            Ok(Commit {
                id: id.trim().to_owned(),
                author: author.trim().to_owned(),
                time: time
                    .trim()
                    .parse()
                    .map_err(|_| format!("{name} returned an invalid commit time"))?,
                summary: summary.trim().to_owned(),
            })
        })
        .collect()
}

pub(super) fn run(
    command: &mut Command,
    name: &str,
    cancellation: &AtomicBool,
    timeout: Duration,
) -> Result<Output, String> {
    command::run(
        command,
        name,
        cancellation,
        timeout,
        OutputLimits {
            stdout: MAX_OUTPUT,
            stderr: MAX_OUTPUT,
        },
        |_| {},
        command::terminal_text,
    )
}

pub(super) fn text(bytes: &[u8], name: &str) -> Result<String, String> {
    std::str::from_utf8(bytes)
        .map(str::trim)
        .map(str::to_owned)
        .map_err(|_| format!("{name} returned invalid UTF-8"))
}
