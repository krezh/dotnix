//! `[features.clock]`: the calendar's settings. Each one left out takes island's default and can be
//! changed in the panel where the panel offers it; one set here is fixed.

use std::{collections::HashSet, path::PathBuf};

use chrono::{NaiveTime, Weekday};
use serde::Deserialize;

use super::{
    holidays, local,
    login::Login,
    maps::{self, Maps},
    reminders::{AllDay, Leads, Remind},
};
use crate::{features::parse_settings, palette};

pub const DEFAULT_SYNC_SECONDS: u64 = 900;
/// Feeds are not fetched more often than this.
pub const LEAST_SYNC_SECONDS: u64 = 60;
pub const DEFAULT_REMINDER_MINUTES: u32 = 10;
pub const DEFAULT_SNOOZE_MINUTES: u32 = 5;
pub const DEFAULT_DASHBOARD_DAYS: u32 = 3;
pub const DEFAULT_DASHBOARD_EVENTS: u32 = 5;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// Calendar events at all; the clock and month stay either way.
    pub enable: Option<bool>,
    pub sync_seconds: Option<u64>,
    /// Calendars can be added in the panel.
    pub allow_adding: Option<bool>,
    /// `monday` to `sunday`.
    pub week_start: Option<String>,
    /// The owner's own, to find their answer among an event's guests.
    pub addresses: Vec<String>,
    /// Where an event's Maps button opens its place: `openstreetmap` or `google`.
    pub maps: Option<String>,
    pub calendars: Vec<CalendarSetting>,
    pub holidays: holidays::Settings,
    pub reminders: Reminders,
    /// How long a reminder can be put off, such as `5m` or `1h`, each a button on it.
    pub snooze: Option<Vec<String>>,
    pub tooltip: Tooltip,
    pub dashboard: Dashboard,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarSetting {
    pub name: String,
    pub color: Option<String>,
    /// Holds the feed's link, which is never written in the config itself. It has this or a `path`.
    pub url_file: Option<PathBuf>,
    /// An `.ics` file or a folder of them on this machine.
    pub path: Option<PathBuf>,
    /// With `password_file`, for a server that asks for them.
    pub username: Option<String>,
    pub password_file: Option<PathBuf>,
    /// For a server that asks for a bearer token.
    pub token_file: Option<PathBuf>,
    pub show: Option<bool>,
    pub sync_seconds: Option<u64>,
    /// Its own; what is left out is as for the others.
    #[serde(default)]
    pub reminders: Reminders,
}

impl CalendarSetting {
    pub fn login(&self) -> Option<Login> {
        if let Some(token_file) = self.token_file.clone() {
            return Some(Login::Bearer { token_file });
        }
        Some(Login::Basic {
            username: self.username.clone()?,
            password_file: self.password_file.clone()?,
        })
    }

    /// Where it is on this machine, for one with a `path`.
    pub fn local(&self) -> Option<PathBuf> {
        local::typed(self.path.as_ref()?.to_str()?)
    }

    fn check_source(&self) -> Result<(), &'static str> {
        let linked = self
            .url_file
            .as_ref()
            .is_some_and(|file| !file.as_os_str().is_empty());
        if linked == self.path.is_some() {
            return Err("needs either a url_file or a path");
        }
        if self.path.is_some() && self.local().is_none() {
            return Err("needs an absolute path, or one under ~");
        }
        let basic = self.username.is_some();
        if basic != self.password_file.is_some() {
            return Err("needs both a username and a password_file, or neither");
        }
        if basic && self.token_file.is_some() {
            return Err("can have a password_file or a token_file, not both");
        }
        if self.path.is_some() && (basic || self.token_file.is_some()) {
            return Err("is on this machine, so it takes no password_file or token_file");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Reminders {
    pub enable: Option<bool>,
    /// Such as `10m`, `1h`, `1d` or `1w`, each a reminder of its own.
    pub before: Option<Vec<String>>,
    /// Whole-day events have no hour to count back from.
    pub all_day: Option<Vec<AllDaySetting>>,
    /// An event's own alarms win over `before` and `all_day`.
    pub use_event_alarms: Option<bool>,
}

impl Reminders {
    /// Whether the times are set here, so the panel cannot change them.
    pub fn fixed(&self) -> bool {
        self.enable.is_some() || self.before.is_some()
    }

    fn before(&self) -> Option<Vec<u32>> {
        let before = self.before.as_ref()?;
        let mut minutes: Vec<u32> = before.iter().filter_map(|each| lead(each)).collect();
        minutes.sort_unstable();
        minutes.dedup();
        Some(minutes)
    }

    fn check(&self) -> Result<(), String> {
        if let Some(before) = &self.before {
            if before.is_empty() {
                return Err(
                    "reminders.before needs a time; enable = false turns reminders off".to_owned(),
                );
            }
            if let Some(each) = before.iter().find(|each| lead(each).is_none()) {
                return Err(format!(
                    "reminders.before must hold times such as 10m, 1h or 1d, got {each:?}"
                ));
            }
        }
        let mut all_day = self.all_day.iter().flatten();
        if let Some(each) = all_day.find(|each| each.read().is_none()) {
            return Err(format!(
                "reminders.all_day needs at as a time such as 09:00, got {:?}",
                each.at
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllDaySetting {
    /// 0 is the event's first day.
    #[serde(default)]
    pub days_before: u32,
    /// Such as `09:00`.
    pub at: String,
}

impl AllDaySetting {
    fn read(&self) -> Option<AllDay> {
        Some(AllDay {
            days_before: self.days_before,
            at: NaiveTime::parse_from_str(self.at.trim(), "%H:%M").ok()?,
        })
    }
}

/// The minutes in `10m`, `1h`, `1d` or `1w`.
fn lead(text: &str) -> Option<u32> {
    let text = text.trim();
    let (count, minutes) = [("m", 1), ("h", 60), ("d", 1_440), ("w", 10_080)]
        .into_iter()
        .find_map(|(unit, minutes)| Some((text.strip_suffix(unit)?, minutes)))?;
    count.trim().parse::<u32>().ok()?.checked_mul(minutes)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tooltip {
    pub next_event: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Dashboard {
    pub enable: Option<bool>,
    pub days: Option<u32>,
    pub max_events: Option<u32>,
}

pub fn weekday(name: &str) -> Option<Weekday> {
    Some(match name.trim().to_ascii_lowercase().as_str() {
        "monday" => Weekday::Mon,
        "tuesday" => Weekday::Tue,
        "wednesday" => Weekday::Wed,
        "thursday" => Weekday::Thu,
        "friday" => Weekday::Fri,
        "saturday" => Weekday::Sat,
        "sunday" => Weekday::Sun,
        _ => return None,
    })
}

impl Settings {
    pub fn enabled(&self) -> bool {
        self.enable.unwrap_or(true)
    }

    pub fn sync_seconds(&self) -> u64 {
        self.sync_seconds
            .unwrap_or(DEFAULT_SYNC_SECONDS)
            .max(LEAST_SYNC_SECONDS)
    }

    pub fn allow_adding(&self) -> bool {
        self.allow_adding.unwrap_or(true)
    }

    pub fn week_start(&self) -> Weekday {
        self.week_start
            .as_deref()
            .and_then(weekday)
            .unwrap_or(Weekday::Mon)
    }

    pub fn maps(&self) -> Maps {
        self.maps
            .as_deref()
            .and_then(Maps::named)
            .unwrap_or_default()
    }

    /// Minutes before a timed event, the shortest first.
    pub fn before(&self) -> Vec<u32> {
        self.reminders
            .before()
            .unwrap_or_else(|| vec![DEFAULT_REMINDER_MINUTES])
    }

    /// When a calendar's events are reminded of: by `own`, what the config sets for it, then by
    /// what was `picked` for it in the panel, and otherwise as the others, whose reminders are
    /// `set`.
    pub fn leads(&self, own: &Reminders, picked: &Remind, set: Option<&[u32]>) -> Leads {
        let before = || {
            own.before()
                .or_else(|| set.map(<[u32]>::to_vec))
                .unwrap_or_else(|| self.before())
        };
        let all_day = own.all_day.as_ref().or(self.reminders.all_day.as_ref());
        Leads {
            before: match picked {
                Remind::Off if !own.fixed() => None,
                Remind::Before(minutes) if !own.fixed() => Some(minutes.clone()),
                _ => own.enable.unwrap_or(set.is_some()).then(before),
            },
            all_day: all_day
                .into_iter()
                .flatten()
                .filter_map(AllDaySetting::read)
                .collect(),
            use_alarms: own
                .use_event_alarms
                .or(self.reminders.use_event_alarms)
                .unwrap_or(true),
        }
    }

    /// Minutes, in the order they are given; none for no snoozing.
    pub fn snoozes(&self) -> Vec<u32> {
        match &self.snooze {
            Some(times) => times.iter().filter_map(|each| lead(each)).collect(),
            None => vec![DEFAULT_SNOOZE_MINUTES],
        }
    }

    pub fn next_event_tip(&self) -> bool {
        self.tooltip.next_event.unwrap_or(true)
    }

    pub fn dashboard(&self) -> bool {
        self.dashboard.enable.unwrap_or(true)
    }

    pub fn dashboard_days(&self) -> u32 {
        self.dashboard.days.unwrap_or(DEFAULT_DASHBOARD_DAYS).max(1)
    }

    pub fn dashboard_events(&self) -> u32 {
        self.dashboard
            .max_events
            .unwrap_or(DEFAULT_DASHBOARD_EVENTS)
            .max(1)
    }

    pub fn check(&self) -> Result<(), String> {
        if let Some(day) = &self.week_start
            && weekday(day).is_none()
        {
            return Err(format!(
                "week_start must be a day such as monday, got {day:?}"
            ));
        }
        if let Some(seconds) = self.sync_seconds
            && seconds < LEAST_SYNC_SECONDS
        {
            return Err(format!(
                "sync_seconds must be at least {LEAST_SYNC_SECONDS}"
            ));
        }
        if let Some(address) = self.addresses.iter().find(|each| !each.contains('@')) {
            return Err(format!(
                "addresses must be email addresses, got {address:?}"
            ));
        }
        if let Some(name) = &self.maps
            && Maps::named(name).is_none()
        {
            return Err(format!(
                "maps must be one of {}, got {name:?}",
                maps::NAMES.join(", ")
            ));
        }
        let mut snoozes = self.snooze.iter().flatten();
        if let Some(each) = snoozes.find(|each| lead(each).is_none_or(|minutes| minutes == 0)) {
            return Err(format!(
                "snooze must hold times such as 5m or 1h, got {each:?}"
            ));
        }
        self.reminders.check()?;
        self.holidays.check()?;
        let mut names = HashSet::new();
        for calendar in &self.calendars {
            let name = calendar.name.trim();
            if name.is_empty() {
                return Err("every calendar needs a name".to_owned());
            }
            if !names.insert(name.to_lowercase()) {
                return Err(format!("two calendars are named {name:?}"));
            }
            calendar
                .check_source()
                .map_err(|why| format!("calendar {name:?} {why}"))?;
            calendar
                .reminders
                .check()
                .map_err(|error| format!("calendar {name:?}: {error}"))?;
            if let Some(color) = &calendar.color
                && palette::color(color).is_none()
            {
                return Err(format!(
                    "calendar {name:?} has color {color:?}; pick one of {}",
                    palette::NAMES.join(", ")
                ));
            }
            if let Some(seconds) = calendar.sync_seconds
                && seconds < LEAST_SYNC_SECONDS
            {
                return Err(format!(
                    "calendar {name:?} needs sync_seconds of at least {LEAST_SYNC_SECONDS}"
                ));
            }
        }
        Ok(())
    }
}

pub fn check(settings: &toml::Value) -> Result<(), String> {
    parse_settings::<Settings>(settings).and_then(|settings| settings.check())
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
