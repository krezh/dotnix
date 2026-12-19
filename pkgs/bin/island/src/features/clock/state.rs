//! What the clock publishes: the minute, and the calendars with their events as the panel, the
//! bar's tooltip and the dashboard show them.

use std::sync::Arc;

use chrono::{DateTime, Local, NaiveDate, Weekday};

use super::events::When;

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calendar {
    pub enabled: bool,
    pub calendars: Vec<Source>,
    /// From the calendars shown, in order of when they start.
    pub events: Vec<Event>,
    pub allow_adding: bool,
    pub week_start: Weekday,
    /// Minutes before an event; `None` for no reminders.
    pub reminder: Setting<Option<u32>>,
    pub next_event_tip: bool,
    pub dashboard: bool,
    pub dashboard_days: u32,
    pub dashboard_events: u32,
    /// No calendar could be reached, with when one was last fetched.
    pub offline: Option<Option<i64>>,
    /// Calendars being fetched for the first time, with nothing saved to show meanwhile.
    pub first_sync: usize,
    pub adding: Adding,
    /// Text read from the clipboard for the field being typed in, numbered so each is taken once.
    pub pasted: Option<(u64, String)>,
}

impl Default for Calendar {
    fn default() -> Self {
        Self {
            enabled: true,
            calendars: Vec::new(),
            events: Vec::new(),
            allow_adding: true,
            week_start: Weekday::Mon,
            reminder: Setting::default(),
            next_event_tip: true,
            dashboard: true,
            dashboard_days: 3,
            dashboard_events: 5,
            offline: None,
            first_sync: 0,
            adding: Adding::default(),
            pasted: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Adding {
    /// Checking a link before it is added.
    pub busy: bool,
    /// Why the last link could not be added.
    pub error: Option<String>,
    /// Counts calendars added, so the panel clears its field once one is.
    pub added: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// `config:NAME` or `added:ID`.
    pub key: String,
    pub name: String,
    pub color: Setting<&'static str>,
    pub host: String,
    /// From the config rather than added in the panel.
    pub config: bool,
    pub shown: Setting<bool>,
    /// Seconds since the epoch.
    pub synced: Option<i64>,
    pub error: Option<String>,
    pub events: usize,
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
    pub link: Option<String>,
    pub when: When,
    pub alarm: Option<i64>,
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

    pub fn all_day(&self) -> bool {
        matches!(self.when, When::Days(..))
    }

    /// When it starts, as an instant; whole days start at this machine's midnight.
    pub fn starts(&self) -> i64 {
        match self.when {
            When::Span(from, _) => from,
            When::Days(first, _) => first
                .and_hms_opt(0, 0, 0)
                .and_then(|at| at.and_local_timezone(Local).earliest())
                .map_or(0, |at| at.timestamp()),
        }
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
        all.sort_by_key(|event| (!event.all_day(), event.starts()));
        all.into_iter()
    }

    pub fn color(&self, event: &Event) -> u32 {
        self.calendars
            .get(event.calendar)
            .and_then(|source| crate::palette::color(source.color.value))
            .unwrap_or(crate::theme::ACCENT)
    }

    pub fn name(&self, event: &Event) -> &str {
        self.calendars
            .get(event.calendar)
            .map_or("", |source| source.name.as_str())
    }

    /// The timed event under way at `now`, if any, and the next to start after it, for the bar's
    /// tooltip.
    pub fn current_and_next(&self, now: i64) -> (Option<&Event>, Option<&Event>) {
        let timed = || self.events.iter().filter(|event| !event.all_day());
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
