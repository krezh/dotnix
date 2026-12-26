use super::super::events::{self, Occurrence};
use super::super::local;
use super::super::login::Login;
use super::super::meta::Meta;
use super::super::reminders::Remind;
use super::super::settings::{Reminders, Settings};
use super::super::state::Setting;
use super::super::store;
use super::message::Message;
use super::source::{Link, Parsed, window};
use crate::time;
use chrono::Utc;
use notify::RecommendedWatcher;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use tracing::{debug, warn};

/// How long after a file changes it is read, for whatever else changes with it.
pub(super) const QUIET: Duration = Duration::from_millis(500);
/// How often files that are watched are read anyway, as the time laid out moves on.
const WATCHED: Duration = Duration::from_secs(86_400);
/// The longest a feed can ask to be left alone.
const MOST_HINT: Duration = Duration::from_secs(86_400);

/// A calendar the worker follows.
pub(super) struct Tracked {
    pub(super) key: String,
    pub(super) name: String,
    pub(super) link: Link,
    pub(super) login: Option<Login>,
    pub(super) host: String,
    pub(super) meta: Meta,
    /// The id it was added under in the panel; `None` for one from the config.
    pub(super) added: Option<i64>,
    pub(super) color: Setting<&'static str>,
    /// Neither set nor picked, so the calendar's own color is used, or this one.
    pub(super) default_color: Option<&'static str>,
    /// How often was picked in the panel, in seconds.
    pub(super) picked: Option<u32>,
    pub(super) shown: Setting<bool>,
    /// What the config sets for it alone.
    pub(super) reminders: Reminders,
    /// What was picked for it in the panel.
    pub(super) remind: Remind,
    pub(super) every: Duration,
    /// How often is not set, so the calendar may ask for less often.
    pub(super) hinted: bool,
    /// Hears its files change, for one on this machine.
    pub(super) watching: Option<RecommendedWatcher>,
    /// Its files changed while they were read.
    pub(super) touched: bool,
    pub(super) occurrences: Vec<Occurrence>,
    pub(super) synced: Option<i64>,
    pub(super) error: Option<String>,
    pub(super) unreachable: bool,
    pub(super) etag: Option<String>,
    pub(super) modified: Option<String>,
    pub(super) next: Instant,
    pub(super) fetching: bool,
    pub(super) generation: u64,
    pub(super) failures: u32,
}

impl Tracked {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        key: String,
        name: String,
        link: Link,
        added: Option<i64>,
        color: Setting<&'static str>,
        shown: Setting<bool>,
        every: Duration,
    ) -> Self {
        Self {
            key,
            name,
            host: link.place(),
            link,
            login: None,
            meta: Meta::default(),
            added,
            color,
            default_color: None,
            picked: None,
            shown,
            reminders: Reminders::default(),
            remind: Remind::default(),
            every,
            hinted: false,
            watching: None,
            touched: false,
            occurrences: Vec::new(),
            synced: None,
            error: None,
            unreachable: false,
            etag: None,
            modified: None,
            next: Instant::now(),
            fetching: false,
            generation: 0,
            failures: 0,
        }
    }

    /// As often as was picked for it, or as the settings say.
    pub(super) fn fetch_every(&mut self, picked: Option<u32>, settings: &Settings) {
        self.picked = picked;
        self.every = Duration::from_secs(picked.map_or_else(|| settings.sync_seconds(), u64::from));
        self.hinted = picked.is_none() && settings.sync_seconds.is_none();
    }

    /// It comes from somewhere else, or is signed in to differently. Whatever is still being
    /// fetched is no longer listened to.
    pub(super) fn move_to(&mut self, link: Link, login: Option<Login>) {
        self.host = link.place();
        self.link = link;
        self.login = login;
        self.generation += 1;
        self.fetching = false;
        self.watching = None;
        self.touched = false;
        self.etag = None;
        self.modified = None;
    }

    /// Takes the place of `old`, the same calendar before the settings changed. Whatever `old` is
    /// still fetching is no longer listened to.
    pub(super) fn follow_on(&mut self, old: &Self) {
        self.generation = old.generation + 1;
        if self.link != old.link || self.login != old.login {
            // What the old link's server said of its feed means nothing to the new one's.
            self.etag = None;
            self.modified = None;
            return;
        }
        // What is not saved, as nothing of one on this machine is, shows as it was.
        let local = self.link.local().is_some();
        if local || self.synced < old.synced {
            self.occurrences.clone_from(&old.occurrences);
            self.synced = old.synced;
            self.describe(old.meta.clone());
            self.etag.clone_from(&old.etag);
            self.modified.clone_from(&old.modified);
        }
        if !local && !old.fetching && old.error.is_none() && old.synced.is_some() {
            self.next = old.next.min(self.next + self.interval());
        }
    }

    /// What was fetched before, shown until the feed is fetched again.
    pub(super) fn load_cached(&mut self) {
        let cached = match store::cached(&self.key) {
            Ok(Some(cached)) => cached,
            Ok(None) => return,
            Err(error) => return warn!("{error}"),
        };
        let now = Utc::now();
        match events::read(&cached.body, window(now.timestamp()), now) {
            Ok((meta, occurrences)) => {
                self.describe(meta);
                self.occurrences = occurrences;
                self.synced = Some(cached.synced);
                self.etag = cached.etag;
                self.modified = cached.modified;
            }
            Err(error) => debug!(calendar = self.name, "cannot read the saved feed: {error}"),
        }
    }

    pub(super) fn describe(&mut self, meta: Meta) {
        if let Some(default) = self.default_color {
            self.color.value = meta.color.unwrap_or(default);
        }
        self.meta = meta;
    }

    /// What was just read of it.
    pub(super) fn take(&mut self, parsed: Parsed, now: Instant) {
        self.describe(parsed.meta);
        self.occurrences = parsed.occurrences;
        if let Some(cached) = parsed.cached {
            if let Err(error) = store::save(&self.key, &cached) {
                warn!("{error}");
            }
            self.etag = cached.etag;
            self.modified = cached.modified;
        }
        self.succeeded(now);
    }

    /// Hears its files change from now on, for one on this machine.
    pub(super) fn listen(&mut self, sender: &Sender<Message>) {
        let Some(path) = self.link.local().filter(|_| self.watching.is_none()) else {
            return;
        };
        let (key, sender) = (self.key.clone(), sender.clone());
        let heard = move || {
            let _ = sender.send(Message::Touched(key.clone()));
        };
        match local::watch(path, heard) {
            Ok(watcher) => self.watching = Some(watcher),
            Err(error) => debug!(calendar = self.name, "{error}"),
        }
    }

    /// How long until it is fetched again.
    pub(super) fn interval(&self) -> Duration {
        if self.watching.is_some() {
            return WATCHED;
        }
        match self.meta.every.filter(|_| self.hinted) {
            Some(every) => every.clamp(self.every, MOST_HINT.max(self.every)),
            None => self.every,
        }
    }

    pub(super) fn succeeded(&mut self, now: Instant) {
        self.synced = Some(time::now());
        self.error = None;
        self.unreachable = false;
        self.failures = 0;
        self.next = now + if self.touched { QUIET } else { self.interval() };
    }
}

#[cfg(test)]
#[path = "tracked_test.rs"]
mod tests;
