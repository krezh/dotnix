//! The clock's worker: the minute, each calendar fetched in turn on a thread of its own, the
//! reminders, and what the panel asks for.

use std::{
    collections::HashSet,
    fs,
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

use chrono::{Local, Timelike, Utc};
use tracing::{debug, info, warn};

use super::{
    events::{self, Occurrence, Window},
    fetch::{self, Failure},
    reminders::{self, JOIN, Lead, SNOOZE, SNOOZE_SECONDS},
    runtime::{Clock, Request},
    settings::{DEFAULT_REMINDER_MINUTES, Settings},
    state::{Adding, Calendar, Event, Setting, Source, State},
    store::{self, Cached},
};
use crate::{
    features::{
        Feature, Feed,
        notice::{self, Post, Reply},
    },
    launch, palette, paste, supervisor,
    supervisor::Ended,
    time,
};

/// How far back and ahead events are laid out.
const BACK_DAYS: i64 = 400;
const AHEAD_DAYS: i64 = 760;
/// The first retry after a calendar fails, doubling each time it fails again.
const RETRY: Duration = Duration::from_secs(60);
/// How long after the minute turns the clock moves, so it never shows the minute before.
const LATE: Duration = Duration::from_millis(5);

pub enum Message {
    Request(Request),
    Fetched {
        key: String,
        generation: u64,
        outcome: Outcome,
    },
    Checked {
        link: String,
        name: String,
        color: &'static str,
        outcome: Result<Parsed, String>,
    },
    Pasted(Result<String, String>),
    Woke,
    Reply(Reply),
}

pub struct Parsed {
    occurrences: Vec<Occurrence>,
    /// The feed's own name for itself.
    name: Option<String>,
    cached: Cached,
}

pub enum Outcome {
    Changed(Parsed),
    Unchanged {
        etag: Option<String>,
        modified: Option<String>,
    },
    Failed(Failure),
    /// The file holding a config calendar's link could not be read.
    Unreadable(String),
}

#[derive(Clone)]
enum Link {
    File(PathBuf),
    Url(String),
}

impl Link {
    fn read(&self) -> Result<String, String> {
        match self {
            Link::Url(url) => Ok(url.clone()),
            Link::File(path) => fs::read_to_string(path)
                .map(|text| text.trim().to_owned())
                .map_err(|error| format!("cannot read {}: {error}", path.display())),
        }
    }
}

/// A calendar the worker follows.
struct Tracked {
    key: String,
    name: String,
    link: Link,
    host: String,
    /// The id it was added under in the panel; `None` for one from the config.
    added: Option<i64>,
    color: Setting<&'static str>,
    shown: Setting<bool>,
    every: Duration,
    occurrences: Vec<Occurrence>,
    synced: Option<i64>,
    error: Option<String>,
    unreachable: bool,
    etag: Option<String>,
    modified: Option<String>,
    next: Instant,
    fetching: bool,
    generation: u64,
    failures: u32,
}

fn window(now: i64) -> Window {
    Window {
        from: now - BACK_DAYS * 86_400,
        to: now + AHEAD_DAYS * 86_400,
    }
}

fn parse(body: String, etag: Option<String>, modified: Option<String>) -> Result<Parsed, String> {
    let now = Utc::now();
    let occurrences = events::occurrences(&body, window(now.timestamp()), now)?;
    let name = events::feed_name(&body);
    Ok(Parsed {
        occurrences,
        name,
        cached: Cached {
            body,
            etag,
            modified,
            synced: time::now(),
        },
    })
}

fn retrieve(link: &Link, etag: Option<&str>, modified: Option<&str>) -> Outcome {
    let url = match link.read() {
        Ok(url) => url,
        Err(error) => return Outcome::Unreadable(error),
    };
    let agent = fetch::agent();
    match fetch::fetch(&agent, &url, etag, modified) {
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

fn until_next_minute() -> Duration {
    let now = Local::now();
    let into = Duration::from_secs(now.second().into())
        + Duration::from_nanos(now.nanosecond().min(999_999_999).into());
    Duration::from_secs(60).saturating_sub(into) + LATE
}

fn minute() -> i64 {
    time::now().div_euclid(60)
}

struct Worker<'a> {
    settings: &'a Settings,
    sender: &'a Sender<Message>,
    tracked: Vec<Tracked>,
    reminder: Setting<Option<u32>>,
    adding: Adding,
    pasted: Option<(u64, String)>,
    /// Reminders already given, by event, so each goes off once.
    reminded: HashSet<String>,
    /// Snoozed reminders, with when they go off again.
    snoozed: Vec<(i64, String)>,
    /// Reminders up to this instant are done.
    checked: i64,
    calendar: Arc<Calendar>,
}

impl<'a> Worker<'a> {
    fn new(settings: &'a Settings, sender: &'a Sender<Message>) -> Self {
        let choices = store::choices().unwrap_or_else(|error| {
            warn!("{error}");
            Default::default()
        });
        let mut tracked = Vec::new();
        for (index, calendar) in settings.calendars.iter().enumerate() {
            let key = format!("config:{}", calendar.name.trim());
            let choice = choices.get(&key).cloned().unwrap_or_default();
            let color = match &calendar.color {
                Some(color) => Setting {
                    value: name_of(color),
                    fixed: true,
                },
                None => Setting {
                    value: choice
                        .color
                        .as_deref()
                        .map_or_else(|| palette::nth(index), name_of),
                    fixed: false,
                },
            };
            let shown = match calendar.show {
                Some(show) => Setting {
                    value: show,
                    fixed: true,
                },
                None => Setting {
                    value: choice.shown.unwrap_or(true),
                    fixed: false,
                },
            };
            let link = Link::File(calendar.url_file.clone());
            let host = link.read().map(|url| fetch::host(&url)).unwrap_or_default();
            tracked.push(Tracked::new(
                key,
                calendar.name.trim().to_owned(),
                link,
                host,
                None,
                color,
                shown,
                Duration::from_secs(
                    calendar
                        .sync_seconds
                        .unwrap_or_else(|| settings.sync_seconds())
                        .max(super::settings::LEAST_SYNC_SECONDS),
                ),
            ));
        }
        if settings.allow_adding() {
            for added in store::added().unwrap_or_else(|error| {
                warn!("{error}");
                Vec::new()
            }) {
                let key = format!("added:{}", added.id);
                let shown = choices.get(&key).and_then(|choice| choice.shown);
                tracked.push(Tracked::new(
                    key,
                    added.name,
                    Link::Url(added.url.clone()),
                    fetch::host(&added.url),
                    Some(added.id),
                    Setting {
                        value: name_of(&added.color),
                        fixed: false,
                    },
                    Setting {
                        value: shown.unwrap_or(true),
                        fixed: false,
                    },
                    Duration::from_secs(settings.sync_seconds()),
                ));
            }
        }
        let keys: Vec<String> = tracked.iter().map(|each| each.key.clone()).collect();
        if let Err(error) = store::keep_feeds(&keys) {
            warn!("{error}");
        }
        for each in &mut tracked {
            each.load_cached();
        }
        let reminder = if settings.reminder_fixed() {
            Setting {
                value: (settings.reminders.enable != Some(false)).then(|| {
                    settings
                        .reminders
                        .minutes_before
                        .unwrap_or(DEFAULT_REMINDER_MINUTES)
                }),
                fixed: true,
            }
        } else {
            let saved = store::pref(store::REMINDER).ok().flatten();
            Setting {
                value: match saved.as_deref() {
                    Some("off") => None,
                    Some(minutes) => minutes.parse().ok().or(Some(DEFAULT_REMINDER_MINUTES)),
                    None => Some(DEFAULT_REMINDER_MINUTES),
                },
                fixed: false,
            }
        };
        let mut worker = Self {
            settings,
            sender,
            tracked,
            reminder,
            adding: Adding::default(),
            pasted: None,
            reminded: HashSet::new(),
            snoozed: Vec::new(),
            checked: time::now(),
            calendar: Arc::default(),
        };
        worker.rebuild();
        worker
    }

    fn lead(&self) -> Lead {
        Lead {
            minutes: self.reminder.value,
            use_alarms: self.settings.use_event_alarms(),
        }
    }

    fn rebuild(&mut self) {
        let calendars: Vec<Source> = self
            .tracked
            .iter()
            .map(|each| Source {
                key: each.key.clone(),
                name: each.name.clone(),
                color: each.color,
                host: each.host.clone(),
                config: each.added.is_none(),
                shown: each.shown,
                synced: each.synced,
                error: each.error.clone(),
                events: each.occurrences.len(),
            })
            .collect();
        let mut events: Vec<Event> = self
            .tracked
            .iter()
            .enumerate()
            .filter(|(_, each)| each.shown.value)
            .flat_map(|(index, each)| {
                each.occurrences.iter().map(move |occurrence| {
                    let start = match occurrence.when {
                        events::When::Span(from, _) => from.to_string(),
                        events::When::Days(first, _) => first.to_string(),
                    };
                    Event {
                        calendar: index,
                        key: format!("{}|{}|{start}", each.key, occurrence.uid),
                        title: occurrence.title.clone(),
                        location: occurrence.location.clone(),
                        description: occurrence.description.clone(),
                        link: occurrence.link.clone(),
                        when: occurrence.when.clone(),
                        alarm: occurrence.alarm,
                        tentative: occurrence.tentative,
                        free: occurrence.free,
                    }
                })
            })
            .collect();
        events.sort_by_key(|event| (event.starts(), event.ends()));
        let reachable = self.tracked.iter().any(|each| !each.unreachable);
        let offline = (!self.tracked.is_empty() && !reachable)
            .then(|| self.tracked.iter().filter_map(|each| each.synced).max());
        let first_sync = self
            .tracked
            .iter()
            .filter(|each| each.synced.is_none() && each.error.is_none())
            .count();
        let settings = self.settings;
        self.calendar = Arc::new(Calendar {
            enabled: settings.enabled(),
            calendars,
            events,
            allow_adding: settings.allow_adding(),
            week_start: settings.week_start(),
            reminder: self.reminder,
            next_event_tip: settings.next_event_tip(),
            dashboard: settings.dashboard(),
            dashboard_days: settings.dashboard_days(),
            dashboard_events: settings.dashboard_events(),
            offline,
            first_sync,
            adding: self.adding.clone(),
            pasted: self.pasted.clone(),
        });
    }

    fn state(&self) -> State {
        State {
            minute: minute(),
            calendar: self.calendar.clone(),
        }
    }

    fn start_due(&mut self) {
        let now = Instant::now();
        for each in &mut self.tracked {
            if each.fetching || each.next > now {
                continue;
            }
            each.fetching = true;
            each.generation += 1;
            let (key, generation, link) = (each.key.clone(), each.generation, each.link.clone());
            let (etag, modified) = (each.etag.clone(), each.modified.clone());
            let sender = self.sender.clone();
            supervisor::spawn("island-calendar-fetch", move || {
                let outcome = retrieve(&link, etag.as_deref(), modified.as_deref());
                let _ = sender.send(Message::Fetched {
                    key,
                    generation,
                    outcome,
                });
            });
        }
    }

    fn fetched(&mut self, key: &str, generation: u64, outcome: Outcome) {
        let Some(each) = self
            .tracked
            .iter_mut()
            .find(|each| each.key == key && each.generation == generation)
        else {
            return;
        };
        each.fetching = false;
        let now = Instant::now();
        let failed = |each: &mut Tracked, error: String, unreachable: bool| {
            each.failures += 1;
            each.error = Some(error);
            each.unreachable = unreachable;
            let backoff = RETRY.saturating_mul(1 << (each.failures - 1).min(10));
            each.next = now + backoff.min(each.every);
        };
        match outcome {
            Outcome::Changed(parsed) => {
                if let Err(error) = store::save(&each.key, &parsed.cached) {
                    warn!("{error}");
                }
                debug!(
                    calendar = each.name,
                    events = parsed.occurrences.len(),
                    "fetched the calendar"
                );
                each.occurrences = parsed.occurrences;
                each.etag = parsed.cached.etag;
                each.modified = parsed.cached.modified;
                each.succeeded(now);
            }
            Outcome::Unchanged { etag, modified } => {
                let synced = time::now();
                if let Err(error) = store::touch(&each.key, synced) {
                    warn!("{error}");
                }
                each.etag = etag.or(each.etag.take());
                each.modified = modified.or(each.modified.take());
                each.succeeded(now);
            }
            Outcome::Failed(Failure::Unreachable(words)) => {
                debug!(calendar = each.name, "cannot reach the calendar: {words}");
                let error = format!("cannot reach: {}", each.host);
                failed(each, error, true);
            }
            Outcome::Failed(Failure::Refused(words)) => {
                warn!(calendar = each.name, "cannot fetch the calendar: {words}");
                failed(each, format!("cannot fetch: {words}"), false);
            }
            Outcome::Unreadable(error) => {
                warn!(calendar = each.name, "{error}");
                failed(each, error, false);
            }
        }
    }

    fn request(&mut self, request: Request) {
        match request {
            Request::Add { link, name, color } => self.add(link, name, color),
            Request::Remove(key) => {
                let Some(index) = self.tracked.iter().position(|each| each.key == key) else {
                    return;
                };
                let Some(id) = self.tracked[index].added else {
                    return;
                };
                match store::remove(id, &key) {
                    Ok(()) => {
                        self.tracked.remove(index);
                    }
                    Err(error) => warn!("{error}"),
                }
            }
            Request::Color(key, color) => {
                let Some(each) = self.tracked.iter_mut().find(|each| each.key == key) else {
                    return;
                };
                if each.color.fixed {
                    return;
                }
                let saved = match each.added {
                    Some(id) => store::set_added_color(id, color),
                    None => store::set_color(&key, color),
                };
                match saved {
                    Ok(()) => each.color.value = color,
                    Err(error) => warn!("{error}"),
                }
            }
            Request::Shown(key, shown) => {
                let Some(each) = self.tracked.iter_mut().find(|each| each.key == key) else {
                    return;
                };
                if each.shown.fixed {
                    return;
                }
                match store::set_shown(&key, shown) {
                    Ok(()) => each.shown.value = shown,
                    Err(error) => warn!("{error}"),
                }
            }
            Request::Reminder(minutes) => {
                if self.reminder.fixed {
                    return;
                }
                let value = minutes.map_or_else(|| "off".to_owned(), |minutes| minutes.to_string());
                match store::set_pref(store::REMINDER, &value) {
                    Ok(()) => self.reminder.value = minutes,
                    Err(error) => warn!("{error}"),
                }
            }
            Request::Sync => self.sync_now(),
            Request::Paste => {
                let sender = self.sender.clone();
                supervisor::spawn("island-paste", move || {
                    let _ = sender.send(Message::Pasted(paste::text()));
                });
            }
        }
    }

    fn sync_now(&mut self) {
        let now = Instant::now();
        for each in &mut self.tracked {
            each.next = now;
        }
    }

    fn add(&mut self, link: String, name: String, color: &'static str) {
        if !self.settings.allow_adding() || self.adding.busy {
            return;
        }
        let address = match fetch::address(&link) {
            Ok(address) => address,
            Err(why) => {
                self.adding.error = Some(format!("cannot use this link: {why}"));
                return;
            }
        };
        if self
            .tracked
            .iter()
            .any(|each| matches!(&each.link, Link::Url(url) if *url == address))
        {
            self.adding.error = Some("cannot add this link: it is already a calendar".to_owned());
            return;
        }
        self.adding.busy = true;
        self.adding.error = None;
        let sender = self.sender.clone();
        supervisor::spawn("island-calendar-check", move || {
            let outcome = match retrieve(&Link::Url(address.clone()), None, None) {
                Outcome::Changed(parsed) => Ok(parsed),
                Outcome::Failed(failure) => Err(failure.words().to_owned()),
                Outcome::Unreadable(error) => Err(error),
                Outcome::Unchanged { .. } => Err("the server sent no calendar".to_owned()),
            };
            let _ = sender.send(Message::Checked {
                link: address,
                name,
                color,
                outcome,
            });
        });
    }

    fn checked(
        &mut self,
        link: String,
        name: String,
        color: &'static str,
        outcome: Result<Parsed, String>,
    ) {
        self.adding.busy = false;
        let parsed = match outcome {
            Ok(parsed) => parsed,
            Err(error) => {
                self.adding.error = Some(format!("cannot fetch this link: {error}"));
                return;
            }
        };
        let host = fetch::host(&link);
        let name = Some(name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .or_else(|| parsed.name.clone())
            .unwrap_or_else(|| host.clone());
        let id = match store::add(&name, color, &link) {
            Ok(id) => id,
            Err(error) => {
                self.adding.error = Some(error);
                return;
            }
        };
        let key = format!("added:{id}");
        if let Err(error) = store::save(&key, &parsed.cached) {
            warn!("{error}");
        }
        info!(calendar = name, "added a calendar");
        let mut each = Tracked::new(
            key,
            name,
            Link::Url(link),
            host,
            Some(id),
            Setting {
                value: color,
                fixed: false,
            },
            Setting {
                value: true,
                fixed: false,
            },
            Duration::from_secs(self.settings.sync_seconds()),
        );
        each.occurrences = parsed.occurrences;
        each.etag = parsed.cached.etag;
        each.modified = parsed.cached.modified;
        each.succeeded(Instant::now());
        self.tracked.push(each);
        self.adding.error = None;
        self.adding.added += 1;
    }

    fn replied(&mut self, reply: Reply) {
        let Reply::Action(key, action) = reply else {
            return;
        };
        let Some(event) = self.calendar.events.iter().find(|event| event.key == key) else {
            return;
        };
        match action.as_str() {
            JOIN => {
                if let Some(link) = &event.link {
                    launch::open(link, "the event's link");
                }
            }
            SNOOZE => {
                self.snoozed.push((time::now() + SNOOZE_SECONDS, key));
                notice::post(Post::Keep {
                    feature: Clock::NAME.to_owned(),
                    keys: self.posted_keys(),
                });
            }
            _ => {}
        }
    }

    /// The reminders still shown, so a snoozed one leaves the notification center.
    fn posted_keys(&self) -> Vec<String> {
        self.reminded
            .iter()
            .filter(|key| !self.snoozed.iter().any(|(_, snoozed)| snoozed == *key))
            .cloned()
            .collect()
    }

    /// Gives every reminder due by now.
    fn remind(&mut self) {
        let now = time::now();
        let lead = self.lead();
        let calendar = self.calendar.clone();
        let mut due: Vec<&Event> = reminders::due(&calendar.events, lead, self.checked, now)
            .into_iter()
            .filter(|event| !self.reminded.contains(&event.key))
            .collect();
        let (woken, waiting): (Vec<_>, Vec<_>) =
            self.snoozed.drain(..).partition(|(at, _)| *at <= now);
        self.snoozed = waiting;
        for (_, key) in woken {
            if let Some(event) = calendar.events.iter().find(|event| event.key == key)
                && event.ends() > now
            {
                due.push(event);
            }
        }
        self.checked = now;
        for event in due {
            self.reminded.insert(event.key.clone());
            notice::post(Post::Show(reminders::notice(
                event,
                &calendar,
                Clock::NAME,
                now,
            )));
        }
    }

    fn next_reminder(&self) -> Option<Instant> {
        let now = time::now();
        let next = reminders::next(&self.calendar.events, self.lead(), self.checked)
            .into_iter()
            .chain(self.snoozed.iter().map(|(at, _)| *at))
            .min()?;
        let wait = u64::try_from((next - now).max(0)).unwrap_or(0);
        Some(Instant::now() + Duration::from_secs(wait))
    }

    fn next_fetch(&self) -> Option<Instant> {
        self.tracked
            .iter()
            .filter(|each| !each.fetching)
            .map(|each| each.next)
            .min()
    }
}

fn name_of(color: &str) -> &'static str {
    let wanted = color.trim().to_ascii_lowercase();
    palette::NAMES
        .iter()
        .find(|name| **name == wanted)
        .copied()
        .unwrap_or(palette::NAMES[0])
}

impl Tracked {
    #[allow(clippy::too_many_arguments)]
    fn new(
        key: String,
        name: String,
        link: Link,
        host: String,
        added: Option<i64>,
        color: Setting<&'static str>,
        shown: Setting<bool>,
        every: Duration,
    ) -> Self {
        Self {
            key,
            name,
            link,
            host,
            added,
            color,
            shown,
            every,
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

    /// What was fetched before, shown until the feed is fetched again.
    fn load_cached(&mut self) {
        let cached = match store::cached(&self.key) {
            Ok(Some(cached)) => cached,
            Ok(None) => return,
            Err(error) => return warn!("{error}"),
        };
        let now = Utc::now();
        match events::occurrences(&cached.body, window(now.timestamp()), now) {
            Ok(occurrences) => {
                self.occurrences = occurrences;
                self.synced = Some(cached.synced);
                self.etag = cached.etag;
                self.modified = cached.modified;
            }
            Err(error) => debug!(calendar = self.name, "cannot read the saved feed: {error}"),
        }
    }

    fn succeeded(&mut self, now: Instant) {
        self.synced = Some(time::now());
        self.error = None;
        self.unreachable = false;
        self.failures = 0;
        self.next = now + self.every;
    }
}

pub fn run(
    feed: &Feed<State>,
    settings: &Settings,
    sender: &Sender<Message>,
    receiver: &Receiver<Message>,
) -> Ended {
    let mut worker = Worker::new(settings, sender);
    if !feed.publish(worker.state()) {
        return Ended::Unwanted;
    }
    let calendars = settings.enabled();
    let mut next_minute = Instant::now() + until_next_minute();
    loop {
        if calendars {
            worker.start_due();
        }
        let deadline = [
            Some(next_minute),
            calendars.then(|| worker.next_fetch()).flatten(),
            calendars.then(|| worker.next_reminder()).flatten(),
        ]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(next_minute);
        let message =
            match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(message) => Some(message),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ended::Unwanted,
            };
        let before = worker.calendar.clone();
        let mut changed = false;
        match message {
            None => {}
            Some(Message::Woke) => {
                next_minute = Instant::now();
                worker.sync_now();
            }
            Some(message) if !calendars => drop(message),
            Some(Message::Request(request)) => {
                worker.request(request);
                changed = true;
            }
            Some(Message::Fetched {
                key,
                generation,
                outcome,
            }) => {
                worker.fetched(&key, generation, outcome);
                changed = true;
            }
            Some(Message::Checked {
                link,
                name,
                color,
                outcome,
            }) => {
                worker.checked(link, name, color, outcome);
                changed = true;
            }
            Some(Message::Pasted(text)) => match text {
                Ok(text) => {
                    let number = worker.pasted.as_ref().map_or(1, |(number, _)| number + 1);
                    worker.pasted = Some((number, text));
                    changed = true;
                }
                Err(error) => debug!("cannot paste: {error}"),
            },
            Some(Message::Reply(reply)) => worker.replied(reply),
        }
        if changed {
            worker.rebuild();
        }
        if calendars {
            worker.remind();
        }
        let ticked = Instant::now() >= next_minute;
        if ticked {
            next_minute = Instant::now() + until_next_minute();
        }
        if (ticked || worker.calendar != before) && !feed.publish(worker.state()) {
            return Ended::Unwanted;
        }
    }
}
