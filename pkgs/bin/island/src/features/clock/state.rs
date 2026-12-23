//! What the clock publishes: the minute, and the calendars with their events as the panel, the
//! bar's tooltip and the dashboard show them.

use std::{fmt, sync::Arc};

use chrono::{DateTime, Local, NaiveDate, Weekday};
use tracing::warn;

use super::{
    about::About, abroad::Abroad, alarms::Alarm, events::When, holidays::Holidays, maps::Maps,
    people::Reply, reminders::Remind, settings::DEFAULT_SYNC_SECONDS,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// Minutes since the epoch.
    pub minute: i64,
    pub calendar: Arc<Calendar>,
}

/// Something the config sets, which the panel then shows but cannot change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Setting<T> {
    pub value: T,
    pub fixed: bool,
}

impl<T> Setting<T> {
    /// What the config sets, or else what was picked, or else `default`.
    pub fn of(set: Option<T>, picked: Option<T>, default: impl FnOnce() -> T) -> Self {
        match set {
            Some(value) => Self { value, fixed: true },
            None => Self::free(picked.unwrap_or_else(default)),
        }
    }

    pub fn free(value: T) -> Self {
        Self {
            value,
            fixed: false,
        }
    }

    /// Takes what the panel picks once it is saved, unless the config sets it.
    pub fn change(&mut self, value: T, save: impl FnOnce(&T) -> Result<(), String>) {
        if self.fixed {
            return;
        }
        match save(&value) {
            Ok(()) => self.value = value,
            Err(error) => warn!("{error}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calendar {
    pub enabled: bool,
    pub calendars: Vec<Source>,
    /// From the calendars shown, in order of when they start.
    pub events: Vec<Event>,
    pub allow_adding: bool,
    pub week_start: Weekday,
    pub maps: Maps,
    pub holidays: Holidays,
    /// Minutes before an event, each a reminder; `None` for no reminders.
    pub reminder: Setting<Option<Vec<u32>>>,
    /// Minutes a reminder can be put off for, each a button on it.
    pub snoozes: Vec<u32>,
    pub next_event_tip: bool,
    pub dashboard: bool,
    pub dashboard_days: u32,
    pub dashboard_events: u32,
    /// No calendar could be reached, with when one was last fetched.
    pub offline: Option<Option<i64>>,
    /// Calendars being fetched for the first time, with nothing saved to show meanwhile.
    pub first_sync: usize,
    pub adding: Check,
    /// A calendar added here being changed.
    pub editing: Check,
    /// How often calendars that do not say are fetched, in seconds; fixed by the config, what they
    /// say does not matter.
    pub sync: Setting<u64>,
    /// Text read from the clipboard for the field being typed in, numbered so each is taken once.
    pub pasted: Option<(u64, String)>,
    pub unread: bool,
}

impl Default for Calendar {
    fn default() -> Self {
        Self {
            enabled: true,
            calendars: Vec::new(),
            events: Vec::new(),
            allow_adding: true,
            week_start: Weekday::Mon,
            maps: Maps::default(),
            holidays: Holidays::default(),
            reminder: Setting::default(),
            snoozes: Vec::new(),
            next_event_tip: true,
            dashboard: true,
            dashboard_days: 3,
            dashboard_events: 5,
            offline: None,
            first_sync: 0,
            adding: Check::default(),
            editing: Check::default(),
            sync: Setting::free(DEFAULT_SYNC_SECONDS),
            pasted: None,
            unread: false,
        }
    }
}

/// Which of the fields typed in is why it was not kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Link,
    Username,
    Secret,
}

/// A link checked before what was typed with it is kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Check {
    pub busy: bool,
    /// Why the last one was not kept.
    pub error: Option<String>,
    /// `None` when no field is to blame, such as when it could not be stored.
    pub fault: Option<Fault>,
    /// Counts those kept, so the panel puts its form away once one is.
    pub done: u64,
    /// Counts links checked, so the answer for one given up on is passed over.
    number: u64,
}

impl Check {
    /// Starts on a link, giving its number.
    pub fn start(&mut self) -> u64 {
        self.stop();
        self.busy = true;
        self.number
    }

    /// Forgets the link being checked, and why the last one was not kept.
    pub fn stop(&mut self) {
        self.number += 1;
        self.busy = false;
        self.error = None;
        self.fault = None;
    }

    /// Whether the link numbered `number` is still waited for, no longer so from now on.
    pub fn answered(&mut self, number: u64) -> bool {
        let waited = self.busy && self.number == number;
        if waited {
            self.busy = false;
        }
        waited
    }

    pub fn fail(&mut self, fault: Option<Fault>, why: String) {
        self.error = Some(why);
        self.fault = fault;
    }

    pub fn finish(&mut self) {
        self.error = None;
        self.fault = None;
        self.done += 1;
    }
}

/// How a calendar added in the panel signs in to its server, without the secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignedIn {
    /// With a password, as this user.
    Password(String),
    Token,
}

/// What the panel can change of a calendar added there.
#[derive(Clone, PartialEq, Eq)]
pub struct Own {
    pub link: String,
    /// In seconds; `None` leaves it to the calendar.
    pub every: Option<u32>,
    pub login: Option<SignedIn>,
}

/// Without the link, which is often all it takes to read the calendar.
impl fmt::Debug for Own {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Own")
            .field("every", &self.every)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// `config:NAME` or `added:ID`.
    pub key: String,
    pub name: String,
    pub color: Setting<&'static str>,
    /// Where it comes from: its server's name, or a path on this machine.
    pub host: String,
    /// What it says it is for.
    pub about: Option<String>,
    /// `None` for one from the config rather than added in the panel.
    pub own: Option<Own>,
    pub shown: Setting<bool>,
    /// Seconds since the epoch.
    pub synced: Option<i64>,
    pub error: Option<String>,
    pub events: usize,
    pub reminders: Setting<Remind>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// Its calendar's place in [`Calendar::calendars`].
    pub calendar: usize,
    /// Tells one time of an event from another, such as for its reminder.
    pub key: String,
    pub title: String,
    pub location: Option<String>,
    pub description: Option<String>,
    pub when: When,
    /// When it is where it was set, if clocks there differ from this machine's.
    pub zone: Option<Abroad>,
    /// One time of a repeating event, changed on its own.
    pub changed: bool,
    /// The owner's own answer, if one of their addresses is asked.
    pub reply: Option<Reply>,
    pub about: Arc<About>,
    pub alarms: Arc<[Alarm]>,
    pub tentative: bool,
    pub free: bool,
}

impl Event {
    /// The days it covers, as this machine sees them.
    pub fn days(&self) -> (NaiveDate, NaiveDate) {
        match self.when {
            When::Days(first, last) => (first, last),
            When::Span(from, to) => {
                let day = |at: i64| {
                    DateTime::from_timestamp(at, 0).map_or_else(
                        || Local::now().date_naive(),
                        |at| at.with_timezone(&Local).date_naive(),
                    )
                };
                // One ending at midnight does not cover the day after.
                (day(from), day((to - 1).max(from)))
            }
        }
    }

    pub fn on(&self, date: NaiveDate) -> bool {
        let (first, last) = self.days();
        first <= date && date <= last
    }

    pub fn declined(&self) -> bool {
        self.reply == Some(Reply::Declined)
    }

    /// Still asked whether they come, as of `now`.
    pub fn unanswered(&self, now: i64) -> bool {
        self.reply == Some(Reply::Waiting) && self.ends() > now
    }

    /// Not certain, by its calendar or by the owner's own answer.
    pub fn maybe(&self) -> bool {
        self.tentative || self.reply == Some(Reply::Tentative)
    }

    /// Over, not certain or declined.
    pub fn muted(&self, now: i64) -> bool {
        self.ends() <= now || self.maybe() || self.declined()
    }

    pub fn repeats(&self) -> bool {
        self.about.repeats.is_some()
    }

    /// Sorts a day's events: whole days first, then by when they start.
    pub fn order(&self) -> (bool, i64) {
        (!self.all_day(), self.starts())
    }

    pub fn all_day(&self) -> bool {
        matches!(self.when, When::Days(..))
    }

    /// When it starts, as an instant; whole days start at this machine's midnight.
    pub fn starts(&self) -> i64 {
        self.when.starts()
    }

    pub fn ends(&self) -> i64 {
        match self.when {
            When::Span(_, to) => to,
            When::Days(_, last) => last
                .succ_opt()
                .and_then(|after| after.and_hms_opt(0, 0, 0))
                .and_then(|at| at.and_local_timezone(Local).earliest())
                .map_or(0, |at| at.timestamp()),
        }
    }
}

impl Calendar {
    pub fn on(&self, date: NaiveDate) -> impl Iterator<Item = &Event> {
        let mut all: Vec<&Event> = self.events.iter().filter(|event| event.on(date)).collect();
        all.sort_by_key(|event| event.order());
        all.into_iter()
    }

    pub fn color(&self, event: &Event) -> u32 {
        let calendar = || Some(self.calendars.get(event.calendar)?.color.value);
        event
            .about
            .color
            .or_else(calendar)
            .and_then(crate::palette::color)
            .unwrap_or(crate::theme::ACCENT)
    }

    /// Where the event is, on a map in the browser.
    pub fn map(&self, event: &Event) -> Option<String> {
        let point = event.about.place.as_ref().and_then(|place| place.point);
        self.maps.link(point, event.location.as_deref())
    }

    pub fn name(&self, event: &Event) -> &str {
        self.calendars
            .get(event.calendar)
            .map_or("", |source| source.name.as_str())
    }

    /// The timed event under way at `now`, if any, and the next to start after it, for the bar's
    /// tooltip; none that were declined.
    pub fn current_and_next(&self, now: i64) -> (Option<&Event>, Option<&Event>) {
        let timed = || {
            self.events
                .iter()
                .filter(|event| !event.all_day() && !event.declined())
        };
        let current = timed()
            .filter(|event| event.starts() <= now && event.ends() > now)
            .min_by_key(|event| (event.starts(), event.ends()));
        let next = timed()
            .filter(|event| event.starts() > now)
            .min_by_key(|event| event.starts());
        (current, next)
    }
}

#[cfg(test)]
#[path = "state_test.rs"]
mod tests;
