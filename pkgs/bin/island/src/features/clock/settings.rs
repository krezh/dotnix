//! `[features.clock]`: the calendar's settings. Each one left out takes island's default and can be
//! changed in the panel where the panel offers it; one set here is fixed.

use std::{collections::HashSet, path::PathBuf};

use chrono::Weekday;
use serde::{Deserialize, Deserializer, de::Error as _};

use super::{
    holidays, local,
    login::Login,
    maps::Maps,
    reminders::{AllDay, Leads, Remind},
    times,
};
use crate::{
    limits::{at_least, filled, within},
    palette,
};

pub const DEFAULT_SYNC_SECONDS: u64 = 900;
pub const DEFAULT_REMINDER_MINUTES: u32 = 10;
pub const DEFAULT_SNOOZE_MINUTES: u32 = 5;
pub const DEFAULT_DASHBOARD_DAYS: u32 = 3;
pub const DEFAULT_DASHBOARD_EVENTS: u32 = 5;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// Calendar events at all; the clock and month stay either way.
    pub enable: Option<bool>,
    /// From once a minute to once a day.
    #[serde(deserialize_with = "within::<60, 86_400, _, _>")]
    pub sync_seconds: Option<u64>,
    /// Calendars can be added in the panel.
    pub allow_adding: Option<bool>,
    /// `monday` to `sunday`.
    #[serde(deserialize_with = "times::weekday")]
    pub week_start: Option<Weekday>,
    /// The owner's own, to find their answer among an event's guests.
    #[serde(deserialize_with = "addresses")]
    pub addresses: Vec<String>,
    /// Where an event's Maps button opens its place: `openstreetmap` or `google`.
    pub maps: Option<Maps>,
    pub calendars: Vec<CalendarSetting>,
    pub holidays: holidays::Settings,
    pub reminders: Reminders,
    /// How long a reminder can be put off, such as `5m` or `1h`, each a button on it; held in
    /// minutes.
    #[serde(deserialize_with = "times::snoozes")]
    pub snooze: Option<Vec<u32>>,
    pub tooltip: Tooltip,
    pub dashboard: Dashboard,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarSetting {
    #[serde(deserialize_with = "filled")]
    pub name: String,
    pub color: Option<palette::Name>,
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
    #[serde(default, deserialize_with = "within::<60, 86_400, _, _>")]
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
    /// Such as `10m`, `1h`, `1d` or `1w`, each a reminder of its own; held in minutes.
    #[serde(deserialize_with = "times::before")]
    pub before: Option<Vec<u32>>,
    /// Whole-day events have no hour to count back from.
    pub all_day: Option<Vec<AllDay>>,
    /// An event's own alarms win over `before` and `all_day`.
    pub use_event_alarms: Option<bool>,
}

impl Reminders {
    /// Whether the times are set here, so the panel cannot change them.
    pub fn fixed(&self) -> bool {
        self.enable.is_some() || self.before.is_some()
    }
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
    #[serde(deserialize_with = "at_least::<1, _, _>")]
    pub days: Option<u32>,
    #[serde(deserialize_with = "at_least::<1, _, _>")]
    pub max_events: Option<u32>,
}

fn addresses<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    let all = Vec::<String>::deserialize(deserializer)?;
    match all.iter().find(|each| !each.contains('@')) {
        Some(each) => Err(D::Error::custom(format!(
            "must be email addresses, got {each:?}"
        ))),
        None => Ok(all),
    }
}

impl Settings {
    pub fn enabled(&self) -> bool {
        self.enable.unwrap_or(true)
    }

    pub fn sync_seconds(&self) -> u64 {
        self.sync_seconds.unwrap_or(DEFAULT_SYNC_SECONDS)
    }

    pub fn allow_adding(&self) -> bool {
        self.allow_adding.unwrap_or(true)
    }

    pub fn week_start(&self) -> Weekday {
        self.week_start.unwrap_or(Weekday::Mon)
    }

    pub fn maps(&self) -> Maps {
        self.maps.unwrap_or_default()
    }

    /// Minutes before a timed event, the shortest first.
    pub fn before(&self) -> Vec<u32> {
        self.reminders
            .before
            .clone()
            .unwrap_or_else(|| vec![DEFAULT_REMINDER_MINUTES])
    }

    /// When a calendar's events are reminded of: by `own`, what the config sets for it, then by
    /// what was `picked` for it in the panel, and otherwise as the others, whose reminders are
    /// `set`.
    pub fn leads(&self, own: &Reminders, picked: &Remind, set: Option<&[u32]>) -> Leads {
        let before = || {
            own.before
                .clone()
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
            all_day: all_day.cloned().unwrap_or_default(),
            use_alarms: own
                .use_event_alarms
                .or(self.reminders.use_event_alarms)
                .unwrap_or(true),
        }
    }

    /// Minutes, in the order they are given; none for no snoozing.
    pub fn snoozes(&self) -> Vec<u32> {
        self.snooze
            .clone()
            .unwrap_or_else(|| vec![DEFAULT_SNOOZE_MINUTES])
    }

    pub fn next_event_tip(&self) -> bool {
        self.tooltip.next_event.unwrap_or(true)
    }

    pub fn dashboard(&self) -> bool {
        self.dashboard.enable.unwrap_or(true)
    }

    pub fn dashboard_days(&self) -> u32 {
        self.dashboard.days.unwrap_or(DEFAULT_DASHBOARD_DAYS)
    }

    pub fn dashboard_events(&self) -> u32 {
        self.dashboard
            .max_events
            .unwrap_or(DEFAULT_DASHBOARD_EVENTS)
    }

    /// What no one setting can tell alone.
    pub fn check(&self) -> Result<(), String> {
        self.holidays.check()?;
        let mut names = HashSet::new();
        for calendar in &self.calendars {
            let name = calendar.name.trim();
            if !names.insert(name.to_lowercase()) {
                return Err(format!("two calendars are named {name:?}"));
            }
            calendar
                .check_source()
                .map_err(|why| format!("calendar {name:?} {why}"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
