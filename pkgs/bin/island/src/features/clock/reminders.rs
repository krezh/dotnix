//! When each event's reminders go off, and the notification each is.

use chrono::{DateTime, Days, Local, NaiveDate, NaiveTime};
use serde::Deserialize;

use super::{
    alarms::Trigger,
    events::When,
    state::{Calendar, Event},
    times::time_of_day,
    view::{PANEL, event_view},
    words,
    zones::Zone,
};
use crate::features::notice::{Notice, NoticeAction, Origin};

pub const SOURCE: &str = "Calendar";
pub const JOIN: &str = "join";
pub const MAPS: &str = "maps";
/// Opens its event in the panel.
const EVENT: &str = "event";
/// Followed by how many minutes.
const SNOOZE: &str = "snooze:";

/// How many seconds the action `key` puts a reminder off for, if it is one that does.
pub fn snooze(key: &str) -> Option<i64> {
    let minutes: u32 = key.strip_prefix(SNOOZE)?.parse().ok()?;
    Some(i64::from(minutes) * 60)
}

/// When a whole-day event is reminded of, by the clock on a day up to its first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllDay {
    /// 0 is the event's first day.
    #[serde(default)]
    pub days_before: u32,
    /// Such as `09:00`.
    #[serde(deserialize_with = "time_of_day")]
    pub at: NaiveTime,
}

impl AllDay {
    fn instant(self, first: NaiveDate) -> Option<i64> {
        let day = first.checked_sub_days(Days::new(self.days_before.into()))?;
        Some(Zone::Here.instant(day.and_time(self.at)))
    }
}

/// How long before its events a calendar reminds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Remind {
    /// As the calendars without their own do.
    #[default]
    Default,
    Off,
    /// Minutes before an event, the shortest first, never none.
    Before(Vec<u32>),
}

impl Remind {
    pub fn before(mut minutes: Vec<u32>) -> Self {
        minutes.sort_unstable();
        minutes.dedup();
        if minutes.is_empty() {
            Self::Default
        } else {
            Self::Before(minutes)
        }
    }

    /// With this time picked, or no longer picked if it was. Without any left, the default again.
    pub fn toggled(&self, minutes: u32) -> Self {
        let Self::Before(before) = self else {
            return Self::Before(vec![minutes]);
        };
        let mut before = before.clone();
        match before.iter().position(|each| *each == minutes) {
            Some(at) => {
                before.remove(at);
            }
            None => before.push(minutes),
        }
        Self::before(before)
    }

    /// As it is stored: `off`, or minutes parted by commas; `None` for the default.
    pub fn written(&self) -> Option<String> {
        match self {
            Self::Default => None,
            Self::Off => Some("off".to_owned()),
            Self::Before(minutes) => {
                let minutes: Vec<String> = minutes.iter().map(u32::to_string).collect();
                Some(minutes.join(","))
            }
        }
    }

    pub fn read(text: &str) -> Self {
        if text == "off" {
            return Self::Off;
        }
        Self::before(
            text.split(',')
                .filter_map(|each| each.trim().parse().ok())
                .collect(),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leads {
    /// Minutes before a timed event; `None` for no reminders at all.
    pub before: Option<Vec<u32>>,
    pub all_day: Vec<AllDay>,
    pub use_alarms: bool,
}

/// One of an event's reminders, told from its others by the instant it goes off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reminder<'a> {
    pub event: &'a Event,
    pub at: i64,
}

impl<'a> Reminder<'a> {
    pub fn key(&self) -> String {
        format!("{}@{}", self.event.key, self.at)
    }

    /// The reminder with this key, while its event is still there.
    pub fn find(events: &'a [Event], key: &str) -> Option<Self> {
        let (event, at) = key.rsplit_once('@')?;
        Some(Self {
            event: events.iter().find(|each| each.key == event)?,
            at: at.parse().ok()?,
        })
    }

    /// Whether a snoozed one is still worth giving: not once its event is over, unless it was for
    /// the end.
    pub fn stands(&self, now: i64) -> bool {
        let ends = self.event.ends();
        ends > now || self.at >= ends
    }
}

/// Every instant the event is reminded of, in order. Its own alarms when it has any and those are
/// used; otherwise the times set. One that was declined has none.
pub fn times(event: &Event, leads: &Leads) -> Vec<i64> {
    let Some(before) = &leads.before else {
        return Vec::new();
    };
    if event.declined() {
        return Vec::new();
    }
    let mut times: Vec<i64> = if leads.use_alarms && !event.alarms.is_empty() {
        event
            .alarms
            .iter()
            .filter_map(|alarm| match alarm.trigger {
                Trigger::Start(offset) => Some(event.starts() + offset),
                Trigger::End(offset) => Some(event.ends() + offset),
                Trigger::At(at) => Some(at),
                Trigger::Never => None,
            })
            .collect()
    } else if let When::Days(first, _) = event.when {
        leads
            .all_day
            .iter()
            .filter_map(|each| each.instant(first))
            .collect()
    } else {
        before
            .iter()
            .map(|minutes| event.starts() - i64::from(*minutes) * 60)
            .collect()
    };
    times.sort_unstable();
    times.dedup();
    times
}

/// Reminders that go off after `after` and by `upto`, with `leads` by calendar. Of several of one
/// event, such as after sleep, only the last.
pub fn due<'a>(events: &'a [Event], leads: &[Leads], after: i64, upto: i64) -> Vec<Reminder<'a>> {
    events
        .iter()
        .filter_map(|event| {
            let at = times(event, leads.get(event.calendar)?)
                .into_iter()
                .rfind(|at| *at > after && *at <= upto)?;
            Some(Reminder { event, at })
        })
        .collect()
}

pub fn late<'a>(events: &'a [Event], leads: &[Leads], upto: i64) -> Vec<Reminder<'a>> {
    events
        .iter()
        .filter(|event| event.starts() > upto)
        .filter_map(|event| {
            let at = times(event, leads.get(event.calendar)?)
                .into_iter()
                .rfind(|at| *at <= upto)?;
            Some(Reminder { event, at })
        })
        .collect()
}

/// The next reminder after `after`.
pub fn next(events: &[Event], leads: &[Leads], after: i64) -> Option<i64> {
    events
        .iter()
        .filter_map(|event| {
            let times = times(event, leads.get(event.calendar)?);
            times.into_iter().find(|at| *at > after)
        })
        .min()
}

/// How soon the event is: `in 5m`, `now` or `ended`; for whole days `today`, `tomorrow` or `in 3d`.
fn soon(event: &Event, now: i64) -> String {
    if now >= event.ends() && event.ends() > event.starts() {
        return "ended".to_owned();
    }
    if let When::Days(first, _) = event.when {
        let today = DateTime::from_timestamp(now, 0)
            .unwrap_or_default()
            .with_timezone(&Local)
            .date_naive();
        return match (first - today).num_days() {
            ..0 => "now".to_owned(),
            0 => "today".to_owned(),
            1 => "tomorrow".to_owned(),
            days => format!("in {days}d"),
        };
    }
    words::until(event.starts(), now)
}

pub fn notice(reminder: &Reminder<'_>, calendar: &Calendar, feature: &str, now: i64) -> Notice {
    let event = reminder.event;
    let title = format!("{} {}", event.title, soon(event, now));
    let body = [Some(words::hours(event)), event.location.clone()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    let mut notice = Notice::new(
        Origin {
            feature: feature.to_owned(),
            source: SOURCE.to_owned(),
            key: reminder.key(),
        },
        SOURCE,
        title,
        body,
    );
    notice.detail = Some(calendar.name(event).to_owned());
    let action = |key: &str, label: String| NoticeAction {
        key: key.to_owned(),
        label,
        opens: None,
        main: false,
    };
    if event.about.links.meeting().is_some() {
        notice.actions.push(action(JOIN, "Join".to_owned()));
    }
    notice.actions.push(NoticeAction {
        opens: Some((PANEL.to_owned(), event_view(event.days().0, &event.key))),
        ..action(EVENT, "Open".to_owned())
    });
    if calendar.map(event).is_some() {
        notice.actions.push(action(MAPS, "Maps".to_owned()));
    }
    notice
        .actions
        .extend(calendar.snoozes.iter().map(|minutes| {
            action(
                &format!("{SNOOZE}{minutes}"),
                format!("Snooze {}", words::lead(*minutes)),
            )
        }));
    notice
}

#[cfg(test)]
#[path = "reminders_test.rs"]
mod tests;
