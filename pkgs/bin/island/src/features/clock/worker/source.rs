use super::super::events::{self, NO_UID, Occurrence, Window};
use super::super::extras;
use super::super::fetch::{self, Failure};
use super::super::local;
use super::super::login::Login;
use super::super::meta::Meta;
use super::super::store::Cached;
use crate::time;
use chrono::Utc;
use std::fs;
use std::path::{Path, PathBuf};
use tracing::warn;

/// How far back and ahead events are laid out.
const BACK_DAYS: i64 = 400;
const AHEAD_DAYS: i64 = 760;

pub struct Parsed {
    pub(super) occurrences: Vec<Occurrence>,
    pub(super) meta: Meta,
    /// `None` for one on this machine, which is there to read again.
    pub(super) cached: Option<Cached>,
}

pub enum Outcome {
    Changed(Parsed),
    Unchanged {
        etag: Option<String>,
        modified: Option<String>,
    },
    Failed(Failure),
    /// A file could not be read: the calendar itself, or one holding its link or login.
    Unreadable(String),
}

#[derive(Clone, PartialEq, Eq)]
pub enum Link {
    /// Holds the address.
    File(PathBuf),
    Url(String),
    /// Calendar files on this machine.
    Local(PathBuf),
}

impl Link {
    /// What was typed in the panel, or was kept of it by [`Link::written`].
    pub(super) fn typed(text: &str) -> Result<Self, String> {
        match local::typed(text) {
            Some(path) => Ok(Link::Local(path)),
            None => fetch::address(text).map(Link::Url),
        }
    }

    pub(super) fn written(&self) -> String {
        match self {
            Link::Url(url) => url.clone(),
            Link::File(path) | Link::Local(path) => path.display().to_string(),
        }
    }

    fn address(&self) -> Result<String, String> {
        match self {
            Link::Url(url) => Ok(url.clone()),
            Link::File(path) | Link::Local(path) => fs::read_to_string(path)
                .map(|text| text.trim().to_owned())
                .map_err(|error| format!("cannot read {}: {error}", path.display())),
        }
    }

    /// Where it leads, as the panel shows it.
    pub(super) fn place(&self) -> String {
        match self {
            Link::Local(path) => local::shown(path),
            _ => self
                .address()
                .map(|url| fetch::host(&url))
                .unwrap_or_default(),
        }
    }

    pub(super) fn local(&self) -> Option<&Path> {
        match self {
            Link::Local(path) => Some(path),
            _ => None,
        }
    }
}

pub(super) fn window(now: i64) -> Window {
    Window {
        from: now - BACK_DAYS * 86_400,
        to: now + AHEAD_DAYS * 86_400,
    }
}

fn parse(body: String, etag: Option<String>, modified: Option<String>) -> Result<Parsed, String> {
    let now = Utc::now();
    let (meta, occurrences) = events::read(&body, window(now.timestamp()), now)?;
    Ok(Parsed {
        occurrences,
        meta,
        cached: Some(Cached {
            body,
            etag,
            modified,
            synced: time::now(),
        }),
    })
}

/// Every file of a calendar on this machine, as one. Of several, one that is no calendar is passed
/// over.
fn gather(path: &Path) -> Outcome {
    let found = match local::read(path) {
        Ok(found) => found,
        Err(error) => return Outcome::Unreadable(error),
    };
    let now = Utc::now();
    let alone = found.files.len() == 1;
    let mut meta = Meta {
        name: found.name,
        color: found.color.as_deref().and_then(extras::nearest),
        ..Meta::default()
    };
    let mut occurrences = Vec::new();
    for (index, (file, body)) in found.files.iter().enumerate() {
        match events::read(body, window(now.timestamp()), now) {
            Ok((own, mut events)) => {
                for event in &mut events {
                    if event.uid.starts_with(NO_UID) {
                        event.uid = format!("{}-{index}", event.uid);
                    }
                }
                meta = meta.or(own);
                occurrences.append(&mut events);
            }
            Err(error) if alone => {
                return Outcome::Unreadable(format!("cannot read {}: {error}", local::shown(file)));
            }
            Err(error) => warn!("cannot read {}: {error}", file.display()),
        }
    }
    Outcome::Changed(Parsed {
        occurrences,
        meta,
        cached: None,
    })
}

pub(super) fn retrieve(
    link: &Link,
    login: Option<&Login>,
    etag: Option<&str>,
    modified: Option<&str>,
) -> Outcome {
    if let Some(path) = link.local() {
        return gather(path);
    }
    let (url, login) = match (link.address(), login.map(Login::header).transpose()) {
        (Ok(url), Ok(login)) => (url, login),
        (Err(error), _) | (_, Err(error)) => return Outcome::Unreadable(error),
    };
    let agent = fetch::agent();
    match fetch::fetch(&agent, &url, login.as_deref(), etag, modified) {
        Ok(fetched) => match fetched.body {
            None => Outcome::Unchanged {
                etag: fetched.etag,
                modified: fetched.modified,
            },
            Some(body) => match parse(body, fetched.etag, fetched.modified) {
                Ok(parsed) => Outcome::Changed(parsed),
                Err(error) => Outcome::Failed(Failure::Refused(error)),
            },
        },
        Err(failure) => Outcome::Failed(failure),
    }
}

#[cfg(test)]
#[path = "source_test.rs"]
mod tests;
