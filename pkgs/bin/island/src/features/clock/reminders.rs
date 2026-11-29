//! When each event's reminder goes off, and the notification it is.

use super::{
    state::{Calendar, Event},
    words,
};
use crate::features::notice::{Notice, NoticeAction, Origin};

pub const SOURCE: &str = "Calendar";
pub const JOIN: &str = "join";
pub const SNOOZE: &str = "snooze";
pub const SNOOZE_SECONDS: i64 = 5 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lead {
    /// Minutes before an event; `None` for no reminders at all.
    pub minutes: Option<u32>,
    pub use_alarms: bool,
}

/// An event's own alarm when it has one and those are used; otherwise the minutes set, for timed
/// events only.
pub fn at(event: &Event, lead: Lead) -> Option<i64> {
    let minutes = lead.minutes?;
    let before = match event.alarm {
        Some(alarm) if lead.use_alarms => alarm,
        _ if event.all_day() => return None,
        _ => i64::from(minutes) * 60,
    };
    Some(event.starts() - before)
}

/// Events whose reminders go off after `after` and by `upto`.
pub fn due<'a>(events: &'a [Event], lead: Lead, after: i64, upto: i64) -> Vec<&'a Event> {
    events
        .iter()
        .filter(|event| at(event, lead).is_some_and(|at| at > after && at <= upto))
        .collect()
}

/// The next reminder after `after`.
pub fn next(events: &[Event], lead: Lead, after: i64) -> Option<i64> {
    events
        .iter()
        .filter_map(|event| at(event, lead))
        .filter(|at| *at > after)
        .min()
}

pub fn notice(event: &Event, calendar: &Calendar, feature: &str, now: i64) -> Notice {
    let starts = event.starts();
    let title = if starts > now {
        format!("{} {}", event.title, words::until(starts, now))
    } else {
        format!("{} now", event.title)
    };
    let body = [Some(words::hours(event)), event.location.clone()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    let mut notice = Notice::new(
        Origin {
            feature: feature.to_owned(),
            source: SOURCE.to_owned(),
            key: event.key.clone(),
        },
        SOURCE,
        title,
        body,
    );
    notice.detail = Some(calendar.name(event).to_owned());
    if event.link.is_some() {
        notice.actions.push(NoticeAction {
            key: JOIN.to_owned(),
            label: "Join".to_owned(),
            opens: None,
        });
    }
    notice.actions.push(NoticeAction {
        key: SNOOZE.to_owned(),
        label: "Snooze 5m".to_owned(),
        opens: None,
    });
    notice
}

#[cfg(test)]
#[path = "reminders_test.rs"]
mod tests;
