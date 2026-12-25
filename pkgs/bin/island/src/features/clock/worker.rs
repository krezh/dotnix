//! The clock's worker: the minute, each calendar fetched in turn on a thread of its own, the
//! reminders, and what the panel asks for.

use std::{
    collections::HashSet,
    fs, panic,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

use chrono::{Local, Timelike, Utc};
use notify::RecommendedWatcher;
use tracing::{debug, info, warn};

use super::{
    events::{self, NO_UID, Occurrence, Window},
    extras,
    fetch::{self, Failure},
    form::{Changes, SignIn},
    holidays::{self, Holidays},
    local,
    login::{Held, Login},
    meta::Meta,
    people,
    reminders::{self, JOIN, Leads, MAPS, Remind, Reminder},
    runtime::{Clock, Request},
    settings::{DEFAULT_REMINDER_MINUTES, Reminders, Settings},
    state::{Calendar, Check, Event, Fault, Own, Setting, Source, State},
    store::{self, Cached},
};
use crate::{
    features::{
        Current, Feature, Feed,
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
const RETRY_FILE: Duration = Duration::from_secs(2);

fn backoff(first: Duration, failures: u32) -> Duration {
    first.saturating_mul(1 << failures.saturating_sub(1).min(10))
}
/// How long after a file changes it is read, for whatever else changes with it.
const QUIET: Duration = Duration::from_millis(500);
/// How often files that are watched are read anyway, as the time laid out moves on.
const WATCHED: Duration = Duration::from_secs(86_400);
/// The longest a feed can ask to be left alone.
const MOST_HINT: Duration = Duration::from_secs(86_400);
/// How long a snoozed reminder waits for its calendar when that is not read yet.
const WAIT_SECONDS: i64 = 60;
const READ_AGAIN: Duration = Duration::from_secs(30);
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
        number: u64,
        link: Link,
        task: Task,
        outcome: Result<Parsed, String>,
    },
    /// The files of a calendar on this machine changed.
    Touched(String),
    Pasted(Result<String, String>),
    Woke,
    Online,
    Reply(Reply),
    /// The settings changed.
    Reloaded,
}

/// What a link is checked for.
pub enum Task {
    Add {
        name: String,
        color: Option<&'static str>,
        otherwise: &'static str,
    },
    Edit {
        /// The calendar's.
        key: String,
        name: String,
        every: Option<u32>,
        login: Option<Login>,
    },
}

pub struct Parsed {
    occurrences: Vec<Occurrence>,
    meta: Meta,
    /// `None` for one on this machine, which is there to read again.
    cached: Option<Cached>,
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
    fn typed(text: &str) -> Result<Self, String> {
        match local::typed(text) {
            Some(path) => Ok(Link::Local(path)),
            None => fetch::address(text).map(Link::Url),
        }
    }

    fn written(&self) -> String {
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
    fn place(&self) -> String {
        match self {
            Link::Local(path) => local::shown(path),
            _ => self
                .address()
                .map(|url| fetch::host(&url))
                .unwrap_or_default(),
        }
    }

    fn local(&self) -> Option<&Path> {
        match self {
            Link::Local(path) => Some(path),
            _ => None,
        }
    }
}

/// A calendar the worker follows.
struct Tracked {
    key: String,
    name: String,
    link: Link,
    login: Option<Login>,
    host: String,
    meta: Meta,
    /// The id it was added under in the panel; `None` for one from the config.
    added: Option<i64>,
    color: Setting<&'static str>,
    /// Neither set nor picked, so the calendar's own color is used, or this one.
    default_color: Option<&'static str>,
    /// How often was picked in the panel, in seconds.
    picked: Option<u32>,
    shown: Setting<bool>,
    /// What the config sets for it alone.
    reminders: Reminders,
    /// What was picked for it in the panel.
    remind: Remind,
    every: Duration,
    /// How often is not set, so the calendar may ask for less often.
    hinted: bool,
    /// Hears its files change, for one on this machine.
    watching: Option<RecommendedWatcher>,
    /// Its files changed while they were read.
    touched: bool,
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

fn retrieve(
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

fn until_next_minute() -> Duration {
    let now = Local::now();
    let into = Duration::from_secs(now.second().into())
        + Duration::from_nanos(now.nanosecond().min(999_999_999).into());
    Duration::from_secs(60).saturating_sub(into) + LATE
}

fn or_unread<T: Default>(read: Result<T, String>, unread: &mut bool) -> T {
    read.unwrap_or_else(|error| {
        if *unread {
            debug!("{error}");
        } else {
            warn!("{error}");
        }
        *unread = true;
        T::default()
    })
}

fn minute() -> i64 {
    time::now().div_euclid(60)
}

struct Worker<'a> {
    settings: Arc<Settings>,
    sender: &'a Sender<Message>,
    tracked: Vec<Tracked>,
    holidays: Holidays,
    reminder: Setting<Option<Vec<u32>>>,
    /// By calendar, as in the state.
    leads: Vec<Leads>,
    adding: Check,
    editing: Check,
    pasted: Option<(u64, String)>,
    /// Reminders already given, by key, so each goes off once.
    reminded: HashSet<String>,
    /// Snoozed reminders, with when they go off again.
    snoozed: Vec<(i64, String)>,
    read_again: Option<Instant>,
    passed_over: bool,
    /// Reminders up to this instant are done.
    checked: i64,
    calendar: Arc<Calendar>,
}

impl<'a> Worker<'a> {
    fn new(settings: Arc<Settings>, sender: &'a Sender<Message>) -> Self {
        let mut unread = false;
        let choices = or_unread(store::choices(), &mut unread);
        let mut tracked = Vec::new();
        for (index, calendar) in settings.calendars.iter().enumerate() {
            let key = format!("config:{}", calendar.name.trim());
            let choice = choices.get(&key).cloned().unwrap_or_default();
            let color = Setting::of(
                calendar.color.as_deref().map(name_of),
                choice.color.as_deref().map(name_of),
                || palette::nth(index),
            );
            let shown = Setting::of(calendar.show, choice.shown, || true);
            let link = match calendar.local() {
                Some(path) => Link::Local(path),
                None => Link::File(calendar.url_file.clone().unwrap_or_default()),
            };
            let mut each = Tracked::new(
                key,
                calendar.name.trim().to_owned(),
                link,
                None,
                color,
                shown,
                Duration::from_secs(
                    calendar
                        .sync_seconds
                        .unwrap_or_else(|| settings.sync_seconds())
                        .max(super::settings::LEAST_SYNC_SECONDS),
                ),
            );
            each.login = calendar.login();
            each.hinted = calendar.sync_seconds.or(settings.sync_seconds).is_none();
            each.default_color =
                (calendar.color.is_none() && choice.color.is_none()).then(|| palette::nth(index));
            each.reminders = calendar.reminders.clone();
            each.remind = choice.reminders;
            tracked.push(each);
        }
        if settings.allow_adding() {
            for added in or_unread(store::added(), &mut unread) {
                let key = format!("added:{}", added.id);
                let choice = choices.get(&key).cloned().unwrap_or_default();
                let mut each = Tracked::new(
                    key,
                    added.name,
                    Link::typed(&added.url).unwrap_or(Link::Url(added.url)),
                    Some(added.id),
                    Setting::free(name_of(&added.color)),
                    Setting::free(choice.shown.unwrap_or(true)),
                    Duration::ZERO,
                );
                each.login = added.login;
                each.fetch_every(added.every, &settings);
                each.remind = choice.reminders;
                tracked.push(each);
            }
        }
        if !unread {
            let keys: Vec<String> = tracked.iter().map(|each| each.key.clone()).collect();
            if let Err(error) = store::keep_feeds(&keys) {
                warn!("{error}");
            }
        }
        for each in &mut tracked {
            each.load_cached();
        }
        let set = settings
            .reminders
            .fixed()
            .then(|| (settings.reminders.enable != Some(false)).then(|| settings.before()));
        let saved = or_unread(store::pref(store::REMINDER), &mut unread);
        let reminder = Setting::of(set, None, || {
            match saved.as_deref().map(Remind::read).unwrap_or_default() {
                Remind::Default => Some(vec![DEFAULT_REMINDER_MINUTES]),
                Remind::Off => None,
                Remind::Before(minutes) => Some(minutes),
            }
        });
        let holidays = holidays::follow(&settings.holidays, settings.allow_adding());
        let mut worker = Self {
            settings,
            sender,
            tracked,
            holidays,
            reminder,
            leads: Vec::new(),
            adding: Check::default(),
            editing: Check::default(),
            pasted: None,
            reminded: or_unread(store::reminded(), &mut unread),
            snoozed: or_unread(store::snoozed(), &mut unread),
            read_again: unread.then(|| Instant::now() + READ_AGAIN),
            passed_over: false,
            checked: time::now(),
            calendar: Arc::default(),
        };
        worker.rebuild();
        worker
    }

    /// Goes on with `settings`, knowing which reminders were given and snoozed, and fetching only
    /// the calendars that are new, changed or failing.
    fn reload(&mut self, settings: Arc<Settings>) {
        let after = Self::new(settings, self.sender);
        let before = std::mem::replace(self, after);
        for each in &mut self.tracked {
            if let Some(old) = before.tracked.iter().find(|old| old.key == each.key) {
                each.follow_on(old);
            }
        }
        self.reminded.extend(before.reminded);
        if before.read_again.is_none() {
            self.snoozed = before.snoozed;
        } else {
            self.snoozed
                .retain(|(_, key)| !before.snoozed.iter().any(|(_, kept)| kept == key));
            self.snoozed.extend(before.snoozed);
        }
        self.passed_over = before.read_again.is_none();
        // While off, neither time nor what is checked was followed.
        if before.settings.enabled() && self.settings.enabled() {
            self.checked = before.checked;
            self.adding = before.adding;
            self.editing = before.editing;
            self.pasted = before.pasted;
        }
        if !self.settings.enabled() {
            notice::post(Post::Keep {
                feature: Clock::NAME.to_owned(),
                keys: Vec::new(),
            });
        }
    }

    fn rebuild(&mut self) {
        let set = self.reminder.value.as_deref();
        self.leads = self
            .tracked
            .iter()
            .map(|each| self.settings.leads(&each.reminders, &each.remind, set))
            .collect();
        let calendars: Vec<Source> = self
            .tracked
            .iter()
            .zip(&self.leads)
            .map(|(each, leads)| Source {
                key: each.key.clone(),
                name: each.name.clone(),
                color: each.color,
                host: each.host.clone(),
                about: each.meta.about.clone(),
                own: each.added.map(|_| Own {
                    link: each.link.written(),
                    every: each.picked,
                    login: each.login.as_ref().and_then(Login::shown),
                }),
                shown: each.shown,
                synced: each.synced,
                error: each.error.clone(),
                events: each.occurrences.len(),
                reminders: Setting::of(
                    each.reminders
                        .fixed()
                        .then(|| leads.before.clone().map_or(Remind::Off, Remind::Before)),
                    None,
                    || each.remind.clone(),
                ),
            })
            .collect();
        let addresses = &self.settings.addresses;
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
                        when: occurrence.when.clone(),
                        zone: occurrence.zone.clone(),
                        changed: occurrence.changed,
                        reply: people::own_reply(&occurrence.about.guests, addresses),
                        about: occurrence.about.clone(),
                        alarms: occurrence.alarms.clone(),
                        tentative: occurrence.tentative,
                        free: occurrence.free,
                    }
                })
            })
            .collect();
        events.sort_by_key(|event| (event.starts(), event.ends()));
        let mut remote = self
            .tracked
            .iter()
            .filter(|each| each.link.local().is_none())
            .peekable();
        let offline = (remote.peek().is_some() && remote.clone().all(|each| each.unreachable))
            .then(|| remote.filter_map(|each| each.synced).max());
        let first_sync = self
            .tracked
            .iter()
            .filter(|each| each.synced.is_none() && each.error.is_none())
            .count();
        let settings = &self.settings;
        self.calendar = Arc::new(Calendar {
            enabled: settings.enabled(),
            calendars,
            events,
            allow_adding: settings.allow_adding(),
            week_start: settings.week_start(),
            maps: settings.maps(),
            holidays: self.holidays.clone(),
            reminder: self.reminder.clone(),
            snoozes: settings.snoozes(),
            next_event_tip: settings.next_event_tip(),
            dashboard: settings.dashboard(),
            dashboard_days: settings.dashboard_days(),
            dashboard_events: settings.dashboard_events(),
            offline,
            first_sync,
            adding: self.adding.clone(),
            editing: self.editing.clone(),
            sync: Setting::of(
                settings.sync_seconds.map(|_| settings.sync_seconds()),
                None,
                || settings.sync_seconds(),
            ),
            pasted: self.pasted.clone(),
            unread: self.read_again.is_some(),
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
            each.touched = false;
            each.generation += 1;
            // Before it is read, so no change is missed.
            each.listen(self.sender);
            let (key, generation, link) = (each.key.clone(), each.generation, each.link.clone());
            let (login, etag, modified) =
                (each.login.clone(), each.etag.clone(), each.modified.clone());
            let sender = self.sender.clone();
            supervisor::spawn("island-calendar-fetch", move || {
                let outcome = panic::catch_unwind(|| {
                    retrieve(&link, login.as_ref(), etag.as_deref(), modified.as_deref())
                })
                .unwrap_or_else(|_| {
                    Outcome::Unreadable("cannot read the calendar: island stopped on it".to_owned())
                });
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
        let failed = |each: &mut Tracked, error: String, unreachable: bool, retry: Duration| {
            each.failures += 1;
            each.error = Some(error);
            each.unreachable = unreachable;
            // What was watched may be gone, and another in its place later.
            each.watching = None;
            each.next = now + backoff(retry, each.failures).min(each.every);
        };
        match outcome {
            Outcome::Changed(parsed) => {
                debug!(
                    calendar = each.name,
                    events = parsed.occurrences.len(),
                    "fetched the calendar"
                );
                each.take(parsed, now);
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
                failed(each, error, true, RETRY);
            }
            Outcome::Failed(Failure::Refused(words)) => {
                warn!(calendar = each.name, "cannot fetch the calendar: {words}");
                failed(each, format!("cannot fetch: {words}"), false, RETRY);
            }
            Outcome::Unreadable(error) => {
                if each.failures == 1 {
                    warn!(calendar = each.name, "{error}");
                } else {
                    debug!(calendar = each.name, "{error}");
                }
                failed(each, error, false, RETRY_FILE);
            }
        }
    }

    fn request(&mut self, request: Request) {
        match request {
            Request::Add {
                link,
                name,
                color,
                otherwise,
            } => self.add(&link, name, color, otherwise),
            Request::StopAdding => self.adding.stop(),
            Request::Edit(changes) => self.edit(changes),
            Request::StopEditing => self.editing.stop(),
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
                let added = each.added;
                each.default_color = None;
                each.color.change(color, |color| match added {
                    Some(id) => store::set_added_color(id, color),
                    None => store::set_color(&key, color),
                });
            }
            Request::Shown(key, shown) => {
                let Some(each) = self.tracked.iter_mut().find(|each| each.key == key) else {
                    return;
                };
                each.shown
                    .change(shown, |shown| store::set_shown(&key, *shown));
            }
            Request::Remind(key, remind) => self.set_remind(&key, |_| remind),
            Request::RemindAt(key, minutes) => self.set_remind(&key, |now| now.toggled(minutes)),
            Request::DefaultRemindAt(minutes) => self.default_remind_at(minutes),
            Request::Holidays(ask) => holidays::ask(&mut self.holidays, ask),
            Request::Sync => self.sync_now(),
            Request::Paste => {
                let sender = self.sender.clone();
                supervisor::spawn("island-paste", move || {
                    let _ = sender.send(Message::Pasted(paste::text()));
                });
            }
        }
    }

    fn set_remind(&mut self, key: &str, change: impl FnOnce(&Remind) -> Remind) {
        let Some(each) = self.tracked.iter_mut().find(|each| each.key == key) else {
            return;
        };
        if each.reminders.fixed() {
            return;
        }
        let remind = change(&each.remind);
        match store::set_reminders(key, &remind) {
            Ok(()) => {
                each.remind = remind;
                self.passed_over = true;
            }
            Err(error) => warn!("{error}"),
        }
    }

    fn default_remind_at(&mut self, minutes: u32) {
        let now = self
            .reminder
            .value
            .clone()
            .map_or(Remind::Off, Remind::Before);
        // Nothing is left to fall back on, so without any time there are no reminders.
        let (value, written) = match now.toggled(minutes) {
            Remind::Before(minutes) => (Some(minutes.clone()), Remind::Before(minutes).written()),
            Remind::Default | Remind::Off => (None, Remind::Off.written()),
        };
        self.reminder.change(value, |_| {
            store::set_pref(store::REMINDER, &written.unwrap_or_default())
        });
        self.passed_over = true;
    }

    fn sync_now(&mut self) {
        let now = Instant::now();
        for each in &mut self.tracked {
            each.next = now;
        }
    }

    fn sync_unreachable(&mut self) {
        let now = Instant::now();
        for each in self.tracked.iter_mut().filter(|each| each.unreachable) {
            each.failures = 0;
            each.next = now;
        }
    }

    fn touched(&mut self, key: &str) {
        if let Some(each) = self.tracked.iter_mut().find(|each| each.key == key) {
            each.touched = true;
            each.next = each.next.min(Instant::now() + QUIET);
        }
    }

    fn add(
        &mut self,
        link: &str,
        name: String,
        color: Option<&'static str>,
        otherwise: &'static str,
    ) {
        if !self.settings.allow_adding() || self.adding.busy {
            return;
        }
        let link = match Link::typed(link) {
            Ok(link) => link,
            Err(why) => {
                self.adding
                    .fail(Some(Fault::Link), format!("cannot use this link: {why}"));
                return;
            }
        };
        if self.tracked.iter().any(|each| each.link == link) {
            self.adding.fail(
                Some(Fault::Link),
                "cannot add this link: it is already a calendar".to_owned(),
            );
            return;
        }
        let number = self.adding.start();
        let task = Task::Add {
            name,
            color,
            otherwise,
        };
        self.check(number, link, None, task);
    }

    /// Changes a calendar added in the panel, once its link is found to lead to one.
    fn edit(&mut self, changes: Changes) {
        if !self.settings.allow_adding() || self.editing.busy {
            return;
        }
        let Changes {
            key,
            name,
            link,
            every,
            sign_in,
        } = changes;
        let Some(each) = self
            .tracked
            .iter()
            .find(|each| each.key == key && each.added.is_some())
        else {
            return;
        };
        let link = match Link::typed(&link) {
            Ok(link) => link,
            Err(why) => return self.editing.fail(Some(Fault::Link), format!("{why}.")),
        };
        if self
            .tracked
            .iter()
            .any(|other| other.key != key && other.link == link)
        {
            return self.editing.fail(
                Some(Fault::Link),
                "cannot use this link: it is already a calendar".to_owned(),
            );
        }
        let login = match sign_in_with(sign_in, each.login.as_ref()) {
            Ok(Some(_)) if link.local().is_some() => {
                return self.editing.fail(
                    Some(Fault::Link),
                    "It is on this machine, so it takes no sign-in.".to_owned(),
                );
            }
            Ok(login) => login,
            Err((fault, why)) => return self.editing.fail(Some(fault), why.to_owned()),
        };
        let name = if name.is_empty() {
            each.name.clone()
        } else {
            name
        };
        let number = self.editing.start();
        let task = Task::Edit {
            key,
            name,
            every,
            login: login.clone(),
        };
        self.check(number, link, login, task);
    }

    fn check(&self, number: u64, link: Link, login: Option<Login>, task: Task) {
        let sender = self.sender.clone();
        supervisor::spawn("island-calendar-check", move || {
            let outcome = match retrieve(&link, login.as_ref(), None, None) {
                Outcome::Changed(parsed) => Ok(parsed),
                Outcome::Failed(failure) => Err(failure.words().to_owned()),
                Outcome::Unreadable(error) => Err(error),
                Outcome::Unchanged { .. } => Err("the server sent no calendar".to_owned()),
            };
            let _ = sender.send(Message::Checked {
                number,
                link,
                task,
                outcome,
            });
        });
    }

    /// Whether the answer was still waited for.
    fn checked(
        &mut self,
        number: u64,
        link: Link,
        task: Task,
        outcome: Result<Parsed, String>,
    ) -> bool {
        let check = match &task {
            Task::Add { .. } => &mut self.adding,
            Task::Edit { .. } => &mut self.editing,
        };
        if !check.answered(number) {
            return false;
        }
        if !self.settings.allow_adding() {
            return true;
        }
        let outcome = outcome.map_err(|error| {
            if link.local().is_some() {
                error
            } else {
                format!("cannot fetch this link: {error}")
            }
        });
        match task {
            Task::Add {
                name,
                color,
                otherwise,
            } => match outcome {
                Ok(parsed) => self.added(link, &name, color, otherwise, parsed),
                Err(error) => self.adding.fail(Some(Fault::Link), error),
            },
            Task::Edit {
                key,
                name,
                every,
                login,
            } => self.edited(&key, name, link, every, login, outcome),
        }
        true
    }

    fn edited(
        &mut self,
        key: &str,
        name: String,
        link: Link,
        every: Option<u32>,
        login: Option<Login>,
        outcome: Result<Parsed, String>,
    ) {
        let Some(each) = self.tracked.iter_mut().find(|each| each.key == key) else {
            return;
        };
        let Some(id) = each.added else {
            return;
        };
        let moved = each.link != link || each.login != login;
        let parsed = match outcome {
            Ok(parsed) => Some(parsed),
            // The rest can change while what it was fetched from cannot be reached.
            Err(_) if !moved => None,
            Err(error) => return self.editing.fail(Some(Fault::Link), error),
        };
        if let Err(error) = store::edit(id, &name, &link.written(), every, login.as_ref()) {
            return self.editing.fail(None, error);
        }
        info!(calendar = name, "changed a calendar");
        each.name = name;
        each.fetch_every(every, &self.settings);
        if moved {
            if let Err(error) = store::forget_feed(key) {
                warn!("{error}");
            }
            each.move_to(link, login);
        }
        let now = Instant::now();
        match parsed {
            Some(parsed) => {
                each.listen(self.sender);
                each.take(parsed, now);
            }
            None => each.next = each.next.min(now + each.interval()),
        }
        self.editing.finish();
    }

    fn added(
        &mut self,
        link: Link,
        name: &str,
        color: Option<&'static str>,
        otherwise: &'static str,
        parsed: Parsed,
    ) {
        let name = Some(name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .or_else(|| parsed.meta.name.clone())
            .or_else(|| local::name(link.local()?))
            .unwrap_or_else(|| link.place());
        let color = color.or(parsed.meta.color).unwrap_or(otherwise);
        let id = match store::add(&name, color, &link.written()) {
            Ok(id) => id,
            Err(error) => {
                self.adding.fail(None, error);
                return;
            }
        };
        let key = format!("added:{id}");
        info!(calendar = name, "added a calendar");
        let mut each = Tracked::new(
            key,
            name,
            link,
            Some(id),
            Setting::free(color),
            Setting::free(true),
            Duration::ZERO,
        );
        each.fetch_every(None, &self.settings);
        each.listen(self.sender);
        each.take(parsed, Instant::now());
        self.tracked.push(each);
        self.adding.finish();
    }

    fn replied(&mut self, reply: Reply) {
        let Reply::Action(key, action) = reply else {
            return;
        };
        let Some(Reminder { event, .. }) = Reminder::find(&self.calendar.events, &key) else {
            return;
        };
        match action.as_str() {
            JOIN => {
                if let Some(link) = event.about.links.meeting() {
                    launch::open(link, "the event's meeting");
                }
            }
            MAPS => {
                if let Some(map) = self.calendar.map(event) {
                    launch::open(&map, "the event's location");
                }
            }
            action => {
                let Some(seconds) = reminders::snooze(action) else {
                    return;
                };
                let until = time::now() + seconds;
                if let Err(error) = store::snooze(&key, until) {
                    warn!("{error}");
                }
                self.snoozed.retain(|(_, snoozed)| *snoozed != key);
                self.snoozed.push((until, key));
                notice::post(Post::Keep {
                    feature: Clock::NAME.to_owned(),
                    keys: self.posted_keys(),
                });
            }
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

    /// Whether the reminder is of a calendar still to be read since island started.
    fn waits_for(&self, key: &str) -> bool {
        self.tracked.iter().any(|each| {
            each.synced.is_none()
                && key
                    .strip_prefix(each.key.as_str())
                    .is_some_and(|rest| rest.starts_with('|'))
        })
    }

    fn given(&mut self, key: String) {
        if let Err(error) = store::remind(&key) {
            debug!("{error}");
        }
        self.reminded.insert(key);
    }

    /// Gives every reminder due by now.
    fn remind(&mut self) {
        let now = time::now();
        let calendar = self.calendar.clone();
        let mut due: Vec<Reminder<'_>> =
            reminders::due(&calendar.events, &self.leads, self.checked, now)
                .into_iter()
                .filter(|reminder| !self.reminded.contains(&reminder.key()))
                .collect();
        let passed_over = std::mem::take(&mut self.passed_over);
        let late = if self.read_again.is_none() {
            reminders::late(&calendar.events, &self.leads, now)
        } else {
            Vec::new()
        };
        for reminder in late {
            let key = reminder.key();
            if self.reminded.contains(&key)
                || due.contains(&reminder)
                || self.snoozed.iter().any(|(_, snoozed)| *snoozed == key)
            {
                continue;
            }
            if passed_over {
                self.given(key);
            } else {
                due.push(reminder);
            }
        }
        let (woken, waiting): (Vec<_>, Vec<_>) =
            self.snoozed.drain(..).partition(|(at, _)| *at <= now);
        self.snoozed = waiting;
        for (_, key) in woken {
            if self.waits_for(&key) {
                self.snoozed.push((now + WAIT_SECONDS, key));
                continue;
            }
            if let Err(error) = store::unsnooze(&key) {
                warn!("{error}");
            }
            if let Some(reminder) = Reminder::find(&calendar.events, &key)
                && reminder.stands(now)
            {
                due.push(reminder);
            }
        }
        self.checked = now;
        for reminder in due {
            self.given(reminder.key());
            let mut notice = reminders::notice(&reminder, &calendar, Clock::NAME, now);
            notice.quiet = !reminder.stands(now);
            notice::post(Post::Show(notice));
        }
    }

    fn next_reminder(&self) -> Option<Instant> {
        let now = time::now();
        let next = reminders::next(&self.calendar.events, &self.leads, self.checked)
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
    palette::named(color).unwrap_or(palette::NAMES[0])
}

/// The login typed in the panel, its secret the one of `kept` unless another is typed.
fn sign_in_with(
    sign_in: SignIn,
    kept: Option<&Login>,
) -> Result<Option<Login>, (Fault, &'static str)> {
    Ok(match sign_in {
        SignIn::None => None,
        SignIn::Password(username, _) if username.is_empty() => {
            return Err((Fault::Username, "It needs a user name."));
        }
        SignIn::Password(username, typed) => {
            let kept = match kept {
                Some(Login::Password { password, .. }) => Some(password.clone()),
                _ => None,
            };
            let password = typed
                .map(Held::from)
                .or(kept)
                .ok_or((Fault::Secret, "It needs a password."))?;
            Some(Login::Password { username, password })
        }
        SignIn::Token(typed) => {
            let kept = match kept {
                Some(Login::Token(token)) => Some(token.clone()),
                _ => None,
            };
            let token = typed
                .map(Held::from)
                .or(kept)
                .ok_or((Fault::Secret, "It needs a token."))?;
            Some(Login::Token(token))
        }
    })
}

impl Tracked {
    #[allow(clippy::too_many_arguments)]
    fn new(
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
    fn fetch_every(&mut self, picked: Option<u32>, settings: &Settings) {
        self.picked = picked;
        self.every = Duration::from_secs(picked.map_or_else(|| settings.sync_seconds(), u64::from));
        self.hinted = picked.is_none() && settings.sync_seconds.is_none();
    }

    /// It comes from somewhere else, or is signed in to differently. Whatever is still being
    /// fetched is no longer listened to.
    fn move_to(&mut self, link: Link, login: Option<Login>) {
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
    fn follow_on(&mut self, old: &Self) {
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
    fn load_cached(&mut self) {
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

    fn describe(&mut self, meta: Meta) {
        if let Some(default) = self.default_color {
            self.color.value = meta.color.unwrap_or(default);
        }
        self.meta = meta;
    }

    /// What was just read of it.
    fn take(&mut self, parsed: Parsed, now: Instant) {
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
    fn listen(&mut self, sender: &Sender<Message>) {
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
    fn interval(&self) -> Duration {
        if self.watching.is_some() {
            return WATCHED;
        }
        match self.meta.every.filter(|_| self.hinted) {
            Some(every) => every.clamp(self.every, MOST_HINT.max(self.every)),
            None => self.every,
        }
    }

    fn succeeded(&mut self, now: Instant) {
        self.synced = Some(time::now());
        self.error = None;
        self.unreachable = false;
        self.failures = 0;
        self.next = now + if self.touched { QUIET } else { self.interval() };
    }
}

pub fn run(
    feed: &Feed<State>,
    settings: &Current<Settings>,
    sender: &Sender<Message>,
    receiver: &Receiver<Message>,
) -> Ended {
    let mut worker = Worker::new(settings.get(), sender);
    if !feed.publish(worker.state()) {
        return Ended::Unwanted;
    }
    let mut next_minute = Instant::now() + until_next_minute();
    loop {
        let calendars = worker.settings.enabled();
        if calendars {
            worker.start_due();
        }
        let deadline = [
            Some(next_minute),
            calendars.then(|| worker.next_fetch()).flatten(),
            calendars.then(|| worker.next_reminder()).flatten(),
            calendars.then_some(worker.read_again).flatten(),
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
            Some(Message::Online) => worker.sync_unreachable(),
            Some(Message::Reloaded) => {
                worker.reload(settings.get());
                changed = true;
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
                number,
                link,
                task,
                outcome,
            }) => {
                changed = worker.checked(number, link, task, outcome);
            }
            Some(Message::Touched(key)) => worker.touched(&key),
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
        if calendars && worker.read_again.is_some_and(|at| at <= Instant::now()) {
            if store::choices().is_ok() {
                worker.reload(worker.settings.clone());
                changed = true;
            } else {
                worker.read_again = Some(Instant::now() + READ_AGAIN);
            }
        }
        if changed {
            worker.rebuild();
        }
        if worker.settings.enabled() {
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
