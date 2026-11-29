//! `[features.clock]`: the calendar's settings. Each one left out takes island's default and can be
//! changed in the panel where the panel offers it; one set here is fixed.

use std::{collections::HashSet, path::PathBuf};

use chrono::Weekday;
use serde::Deserialize;

use super::palette;
use crate::features::parse_settings;

pub const DEFAULT_SYNC_SECONDS: u64 = 900;
/// Feeds are not fetched more often than this.
pub const LEAST_SYNC_SECONDS: u64 = 60;
pub const DEFAULT_REMINDER_MINUTES: u32 = 10;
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
    pub calendars: Vec<CalendarSetting>,
    pub reminders: Reminders,
    pub tooltip: Tooltip,
    pub dashboard: Dashboard,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarSetting {
    pub name: String,
    pub color: Option<String>,
    /// Holds the feed's link, which is never written in the config itself.
    pub url_file: PathBuf,
    pub show: Option<bool>,
    pub sync_seconds: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Reminders {
    pub enable: Option<bool>,
    pub minutes_before: Option<u32>,
    /// An event's own alarm wins over `minutes_before`.
    pub use_event_alarms: Option<bool>,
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

    pub fn use_event_alarms(&self) -> bool {
        self.reminders.use_event_alarms.unwrap_or(true)
    }

    /// Whether the reminder is set here, so the panel cannot change it.
    pub fn reminder_fixed(&self) -> bool {
        self.reminders.enable.is_some() || self.reminders.minutes_before.is_some()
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
        let mut names = HashSet::new();
        for calendar in &self.calendars {
            let name = calendar.name.trim();
            if name.is_empty() {
                return Err("every calendar needs a name".to_owned());
            }
            if !names.insert(name.to_lowercase()) {
                return Err(format!("two calendars are named {name:?}"));
            }
            if calendar.url_file.as_os_str().is_empty() {
                return Err(format!("calendar {name:?} needs a url_file"));
            }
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
