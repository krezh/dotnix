//! The event the bar's clock counts down to: one about to start, or one under way until it ends.

use super::state::{Calendar, Event};
use crate::units;

/// How long before it starts an event shows.
const AHEAD_SECONDS: i64 = 15 * 60;

/// How long until it starts or ends, in its calendar's color.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Soon {
    pub color: u32,
    pub words: String,
}

/// The next to start, once that is near, over one still under way.
pub fn at(calendar: &Calendar, now: i64) -> Option<Soon> {
    if !calendar.enabled {
        return None;
    }
    let timed = || {
        calendar
            .events
            .iter()
            .filter(|event| !event.all_day() && !event.declined())
    };
    let left = |to: i64| units::span(u64::try_from(to - now).unwrap_or(0));
    let soon = |event: &Event, words: String| Soon {
        color: calendar.color(event),
        words,
    };
    let coming = timed()
        .filter(|event| event.starts() > now && event.starts() - now <= AHEAD_SECONDS)
        .min_by_key(|event| event.starts())
        .map(|event| soon(event, format!("in {}", left(event.starts()))));
    coming.or_else(|| {
        timed()
            .filter(|event| event.starts() <= now && now < event.ends())
            .min_by_key(|event| event.ends())
            .map(|event| soon(event, format!("{} left", left(event.ends()))))
    })
}

#[cfg(test)]
#[path = "soon_test.rs"]
mod tests;
