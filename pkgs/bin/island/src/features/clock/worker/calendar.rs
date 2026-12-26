use super::super::events;
use super::super::holidays::{self, Holidays};
use super::super::login::Login;
use super::super::people;
use super::super::reminders::{Leads, Remind};
use super::super::runtime::Clock;
use super::super::settings::{DEFAULT_REMINDER_MINUTES, Settings};
use super::super::state::{Calendar, Check, Event, Own, Setting, Source, State};
use super::super::store;
use super::message::Message;
use super::source::Link;
use super::tracked::Tracked;
use crate::features::Feature;
use crate::features::notice::{self, Post};
use crate::palette;
use crate::time;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use tracing::{debug, warn};

pub(super) const READ_AGAIN: Duration = Duration::from_secs(30);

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

pub(super) struct Worker<'a> {
    pub(super) settings: Arc<Settings>,
    pub(super) sender: &'a Sender<Message>,
    pub(super) tracked: Vec<Tracked>,
    pub(super) holidays: Holidays,
    pub(super) reminder: Setting<Option<Vec<u32>>>,
    /// By calendar, as in the state.
    pub(super) leads: Vec<Leads>,
    pub(super) adding: Check,
    pub(super) editing: Check,
    pub(super) pasted: Option<(u64, String)>,
    /// Reminders already given, by key, so each goes off once.
    pub(super) reminded: HashSet<String>,
    /// Snoozed reminders, with when they go off again.
    pub(super) snoozed: Vec<(i64, String)>,
    pub(super) read_again: Option<Instant>,
    pub(super) passed_over: bool,
    /// Reminders up to this instant are done.
    pub(super) checked: i64,
    pub(super) calendar: Arc<Calendar>,
}

impl<'a> Worker<'a> {
    pub(super) fn new(settings: Arc<Settings>, sender: &'a Sender<Message>) -> Self {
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
                        .max(super::super::settings::LEAST_SYNC_SECONDS),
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
    pub(super) fn reload(&mut self, settings: Arc<Settings>) {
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

    pub(super) fn rebuild(&mut self) {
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

    pub(super) fn state(&self) -> State {
        State {
            minute: minute(),
            calendar: self.calendar.clone(),
        }
    }
}

fn name_of(color: &str) -> &'static str {
    palette::named(color).unwrap_or(palette::NAMES[0])
}
