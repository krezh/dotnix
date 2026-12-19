//! How the calendar words times: an event's hours, a day's name, how soon something starts.

use chrono::{DateTime, Datelike, Local, NaiveDate};

use super::state::Event;
use crate::units;

pub fn clock(at: i64) -> String {
    DateTime::from_timestamp(at, 0).map_or_else(String::new, |at| {
        at.with_timezone(&Local).format("%H:%M").to_string()
    })
}

/// `14:00 – 15:00`, `All day`, or across days `Mon 23:00 – Tue 01:00`.
pub fn hours(event: &Event) -> String {
    if event.all_day() {
        let (first, last) = event.days();
        return if first == last {
            "All day".to_owned()
        } else {
            format!("{} – {}", short_day(first), short_day(last))
        };
    }
    let (first, last) = event.days();
    if first == last {
        format!("{} – {}", clock(event.starts()), clock(event.ends()))
    } else {
        format!(
            "{} {} – {} {}",
            first.format("%a"),
            clock(event.starts()),
            last.format("%a"),
            clock(event.ends())
        )
    }
}

/// `Day 2 of 4` for a multi-day all-day event on `day`.
pub fn day_progress(event: &Event, day: NaiveDate) -> Option<String> {
    if !event.all_day() {
        return None;
    }
    let (first, last) = event.days();
    let total = (last - first).num_days() + 1;
    if total <= 1 {
        return None;
    }
    let index = (day - first).num_days() + 1;
    (1..=total)
        .contains(&index)
        .then(|| format!("Day {index} of {total}"))
}

pub fn short_day(day: NaiveDate) -> String {
    day.format("%a %-d %b").to_string()
}

/// `Monday 30 November`.
pub fn long_day(day: NaiveDate) -> String {
    day.format("%A %-d %B").to_string()
}

/// `Today`, `Tomorrow`, `Thursday 3 December`, or with its year once it is in another.
pub fn day(day: NaiveDate, today: NaiveDate) -> String {
    if let Some(near) = near(day, today) {
        near.to_owned()
    } else if day.year() == today.year() {
        long_day(day)
    } else {
        day.format("%A %-d %B %Y").to_string()
    }
}

/// `Today`, `Tomorrow` or `Yesterday`, for a day near `today`.
pub fn near(day: NaiveDate, today: NaiveDate) -> Option<&'static str> {
    match (day - today).num_days() {
        0 => Some("Today"),
        1 => Some("Tomorrow"),
        -1 => Some("Yesterday"),
        _ => None,
    }
}

/// How far off a moment is: `in 2h 55m`, or `now` once it has come.
pub fn until(at: i64, now: i64) -> String {
    let seconds = at - now;
    if seconds < 60 {
        "now".to_owned()
    } else {
        format!("in {}", units::span(seconds.unsigned_abs()))
    }
}

pub fn events(count: usize) -> String {
    units::plural(count, "event", "events")
}

#[cfg(test)]
#[path = "words_test.rs"]
mod tests;
