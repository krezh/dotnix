use std::{sync::Arc, time::Duration};

use crate::units::{self, Label};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The settings name the program that downloads.
    pub enabled: bool,
    /// Newest first.
    pub downloads: Arc<Vec<Download>>,
    pub adding: Adding,
    /// Text read from the clipboard for the field, numbered so each is taken once.
    pub pasted: Option<(u64, String)>,
}

/// What became of the links typed into the field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Adding {
    pub added: u64,
    pub refused: u64,
    /// Why the last was refused.
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    /// Stays the same when it is tried again.
    pub id: u64,
    pub name: String,
    pub stage: Stage,
    /// 0 while the server has not said.
    pub total: u64,
    pub done: u64,
    /// A second.
    pub rate: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Waiting,
    Active,
    Paused,
    Finished {
        /// In seconds since 1970.
        at: i64,
        /// Its file was moved or deleted since.
        gone: bool,
    },
    /// With why, in words that go on a sentence.
    Failed(String),
}

impl Download {
    pub fn is_running(&self) -> bool {
        matches!(self.stage, Stage::Waiting | Stage::Active)
    }

    /// Running or paused, so there is more of it to come.
    pub fn is_under_way(&self) -> bool {
        self.is_running() || self.stage == Stage::Paused
    }

    pub fn is_finished(&self) -> bool {
        matches!(self.stage, Stage::Finished { .. })
    }

    /// How much of it is here, 0 while its size is not known.
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.done as f64 / self.total as f64).clamp(0.0, 1.0) as f32
        }
    }

    fn amount(&self) -> String {
        if self.total == 0 {
            units::bytes(self.done)
        } else {
            format!(
                "{} of {}",
                units::bytes(self.done),
                units::bytes(self.total)
            )
        }
    }

    /// Under its name: how far it has come, or how it ended.
    pub fn line(&self, now: i64) -> String {
        match &self.stage {
            Stage::Waiting => "Waiting".to_owned(),
            Stage::Active if self.total == 0 && self.done == 0 => "Starting".to_owned(),
            Stage::Active => {
                let mut line = self.amount();
                if self.rate > 0 {
                    line = format!("{line} · {}", units::rate(self.rate as f64));
                    if self.total > self.done {
                        let left = (self.total - self.done).div_ceil(self.rate);
                        line = format!("{line} · {} left", units::running(left));
                    }
                }
                line
            }
            Stage::Paused => format!("Paused · {}", self.amount()),
            Stage::Finished { gone: true, .. } => {
                format!("{} · no longer in its folder", units::bytes(self.total))
            }
            Stage::Finished { at, .. } => {
                format!("{} · {}", units::bytes(self.total), units::ago(now - at))
            }
            Stage::Failed(reason) => format!("Cannot download: {reason}"),
        }
    }

    /// When [`Download::line`] next changes only by the time.
    pub fn next_change(&self, now: i64) -> Option<Duration> {
        match self.stage {
            Stage::Finished { at, gone: false } => {
                let since = Duration::from_secs(u64::try_from(now - at).unwrap_or(0));
                Some(units::next_change(Label::Ago, since))
            }
            _ => None,
        }
    }
}

impl State {
    pub fn running(&self) -> usize {
        self.downloads
            .iter()
            .filter(|download| download.is_running())
            .count()
    }

    pub fn is_under_way(&self) -> bool {
        self.downloads.iter().any(Download::is_under_way)
    }

    pub fn has_finished(&self) -> bool {
        self.downloads.iter().any(Download::is_finished)
    }

    /// What is under way as one, as the droplet shows it.
    pub fn overall(&self) -> Overall {
        let mut overall = Overall::default();
        for download in self.downloads.iter().filter(|each| each.is_under_way()) {
            overall.running |= download.is_running();
            overall.rate += download.rate;
            overall.here += download.done;
            if download.total > 0 {
                overall.done += download.done;
                overall.total += download.total;
            }
        }
        overall
    }

    /// Beside the panel's title, such as `2 active · 95 MB/s`.
    pub fn summary(&self) -> String {
        let overall = self.overall();
        match self.running() {
            0 if self.is_under_way() => "Paused".to_owned(),
            0 => String::new(),
            running if overall.rate == 0 => format!("{running} active"),
            running => format!("{running} active · {}", units::rate(overall.rate as f64)),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Overall {
    /// At least one is not paused.
    pub running: bool,
    pub rate: u64,
    /// Of every one, whether or not its size is known.
    pub here: u64,
    /// Of those whose size is known.
    pub done: u64,
    pub total: u64,
}

impl Overall {
    /// `None` while no size is known.
    pub fn fraction(&self) -> Option<f32> {
        (self.total > 0).then(|| (self.done as f64 / self.total as f64).clamp(0.0, 1.0) as f32)
    }

    pub fn words(&self) -> String {
        match self.fraction() {
            // Only all of it is 100%.
            Some(fraction) => format!("{}%", (fraction * 100.0) as u32),
            None => units::bytes(self.here),
        }
    }
}

/// Far longer than servers take.
const LONGEST: usize = 32 * 1024;
const SCHEMES: [&str; 3] = ["https", "http", "sftp"];
pub const WANTED: &str = "It must start with https://, http:// or sftp://.";

/// The link to download, or why `text` is none.
pub fn link(text: &str) -> Result<String, &'static str> {
    let text = text.trim();
    if text.len() > LONGEST {
        return Err("This link is too long.");
    }
    let (scheme, rest) = text.split_once("://").ok_or(WANTED)?;
    if !SCHEMES
        .iter()
        .any(|known| scheme.eq_ignore_ascii_case(known))
    {
        return Err(WANTED);
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() || rest.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return Err("This is not a link to a file.");
    }
    Ok(text.to_owned())
}

/// Why a download failed, by the engine's error code, or else as it says itself.
pub fn reason(code: i32, message: &str) -> String {
    match code {
        2 | 5 => "the server stopped sending",
        3 | 4 => "the server does not have it",
        6 => "the connection was lost",
        8 => "the server cannot go on from the middle",
        9 => "the disk is full",
        15..=18 => "the file cannot be written",
        19 => "the server was not found",
        23 => "the link leads in circles",
        24 => "the server asks for a sign-in",
        29 => "the server is not available now",
        22 if message.contains("403") => "the server does not allow it",
        22 if message.contains("401") => "the server asks for a sign-in",
        _ if message.is_empty() => "something went wrong",
        _ => message,
    }
    .to_owned()
}

#[cfg(test)]
#[path = "state_test.rs"]
mod tests;
