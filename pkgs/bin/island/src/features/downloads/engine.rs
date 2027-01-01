//! aria2-next, started anew for each download: how it is told what to do, and what it says while
//! it runs. It listens nowhere; stopping it is how a download is paused.

use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

use crate::running::{self, Running, Said};

/// The engine's code for a server that cannot send the rest of a file alone.
pub const CANNOT_RESUME: i32 = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// Under a name no file has yet.
    Fresh,
    /// On with the unfinished file of this name, from the engine's record of it.
    Resume(String),
    /// Writes over the unfinished file of this name.
    Over(String),
}

pub struct Order<'a> {
    pub link: &'a str,
    pub dir: &'a Path,
    /// The engine's record of this one download, in a folder no other uses.
    pub record: &'a Path,
    pub start: Start,
}

/// What one line says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    Progress { done: u64, total: u64, rate: u64 },
    File(PathBuf),
    Complete(PathBuf),
    Failed(String),
}

/// Whether the engine kept how far it came.
pub fn has_record(record: &Path) -> bool {
    record.join("stream/state.db").is_file()
}

fn args(dir: &Path, record: &Path) -> Vec<String> {
    let mut args: Vec<String> = [
        "--no-conf",
        "--no-netrc",
        // The link goes in here, so no other program sees it among the arguments.
        "--input-file=-",
        "--summary-interval=1",
        "--download-result=hide",
        "--enable-color=false",
        // A downloaded torrent is a file like any other.
        "--follow-torrent=false",
        "--follow-metalink=false",
    ]
    .map(str::to_owned)
    .into();
    args.push(format!("--dir={}", dir.display()));
    args.push(format!("--state-dir={}", record.display()));
    // Should island be killed, nobody is left to stop it.
    args.push(format!("--stop-with-process={}", std::process::id()));
    args
}

/// The link, and what applies to it alone on lines set in beneath it.
fn input(link: &str, start: &Start) -> String {
    match start {
        Start::Fresh => format!("{link}\n"),
        Start::Resume(name) => format!("{link}\n  out={name}\n  continue=true\n"),
        Start::Over(name) => format!("{link}\n  out={name}\n  allow-overwrite=true\n"),
    }
}

pub fn start(
    program: &str,
    order: &Order<'_>,
    tell: impl FnMut(Said) + Send + 'static,
) -> Result<Running, String> {
    let made = |error: std::io::Error| format!("a folder cannot be made: {error}");
    fs::create_dir_all(order.dir).map_err(made)?;
    if !matches!(order.start, Start::Resume(_)) {
        forget(order.record);
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(order.record)
        .map_err(made)?;
    running::start(
        program,
        &args(order.dir, order.record),
        &input(order.link, &order.start),
        tell,
    )
}

/// Removes the engine's record of a download that is over.
pub fn forget(record: &Path) {
    if let Err(error) = fs::remove_dir_all(record)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(path = %record.display(), "cannot remove a download's record: {error}");
    }
}

/// Such as `12.8MiB`, as the engine rounds it.
fn size(text: &str) -> Option<u64> {
    let digits = text.find(|c: char| !c.is_ascii_digit() && c != '.')?;
    let (number, unit) = text.split_at(digits);
    let power = match unit {
        "B" => 0,
        "KiB" => 1,
        "MiB" => 2,
        "GiB" => 3,
        "TiB" => 4,
        _ => return None,
    };
    let number: f64 = number.parse().ok()?;
    Some((number * 1024_f64.powi(power)) as u64)
}

/// `[#5795db 2.9MiB/24.0MiB(11%) CN:9 DL:2.9MiB ETA:7s]`
fn progress(line: &str) -> Option<News> {
    let mut words = line
        .strip_prefix("[#")?
        .strip_suffix(']')?
        .split_whitespace()
        .skip(1);
    let (done, total) = words.next()?.split_once('/')?;
    let total = total.split('(').next()?;
    let rate = words.find_map(|word| word.strip_prefix("DL:"));
    Some(News::Progress {
        done: size(done)?,
        total: size(total)?,
        rate: rate.and_then(size).unwrap_or(0),
    })
}

pub fn read(line: &str) -> Option<News> {
    if let Some(path) = line.strip_prefix("FILE: ") {
        return Some(News::File(PathBuf::from(path)));
    }
    if line.starts_with("[#") {
        return progress(line);
    }
    // `01/01 16:21:21 [notice] Download ef3be8b2db0c3c5c failed: HTTP 403`
    let (_, said) = line.split_once("[notice] Download ")?;
    if let Some(path) = said.strip_prefix("complete: ") {
        return Some(News::Complete(PathBuf::from(path)));
    }
    let (_, why) = said.split_once(" failed: ")?;
    Some(News::Failed(why.to_owned()))
}

#[cfg(test)]
#[path = "engine_test.rs"]
mod tests;
