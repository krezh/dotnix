//! How the calendar words times: an event's hours, a day's name, how soon something starts.

use chrono::{DateTime, Datelike, Local, NaiveDate};

use super::state::Event;
use crate::units;

pub fn clock(at: i64) -> String {
    DateTime::from_timestamp(at, 0).map_or_else(String::new, |at| {
        at.with_timezone(&Local).format("%H:%M").to_string()
    })
}

fn weekday(at: i64) -> String {
    DateTime::from_timestamp(at, 0).map_or_else(String::new, |at| {
        at.with_timezone(&Local).format("%a").to_string()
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
            weekday(event.ends()),
            clock(event.ends())
        )
    }
}

/// `Until 15:00`, or on a later day `Until Tue 01:00`.
pub fn ending(event: &Event) -> String {
    let (first, last) = event.days();
    let end = clock(event.ends());
    if first == last {
        format!("Until {end}")
    } else {
        format!("Until {} {end}", weekday(event.ends()))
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

/// `15 minutes`, `hour` or `day`, after "every".
pub fn every(seconds: u64) -> String {
    match seconds {
        3_600 => "hour".to_owned(),
        86_400 => "day".to_owned(),
        _ if seconds.is_multiple_of(86_400) => units::plural(seconds / 86_400, "day", "days"),
        _ if seconds.is_multiple_of(3_600) => units::plural(seconds / 3_600, "hour", "hours"),
        _ if seconds.is_multiple_of(60) && seconds < 3_600 => {
            units::plural(seconds / 60, "minute", "minutes")
        }
        _ => units::span(seconds),
    }
}

/// When an event is, wherever it is listed: `Wed 30 Dec, 10:00 – 11:30`, with its year once it is
/// most of one away.
pub fn dated(event: &Event, today: NaiveDate) -> String {
    const FAR_DAYS: i64 = 300;
    let (first, last) = event.days();
    let day = |day: NaiveDate| {
        if (day - today).num_days().abs() > FAR_DAYS {
            day.format("%a %-d %b %Y").to_string()
        } else {
            short_day(day)
        }
    };
    match (event.all_day(), first == last) {
        (true, true) => format!("{}, all day", day(first)),
        (true, false) => format!("{} – {}", day(first), day(last)),
        (false, true) => format!("{}, {}", day(first), hours(event)),
        (false, false) => format!(
            "{}, {} – {} {}",
            day(first),
            clock(event.starts()),
            weekday(event.ends()),
            clock(event.ends())
        ),
    }
}

/// How long before an event a reminder comes: `10m`, `1h`, `2d`, or `1h 30m`.
pub fn lead(minutes: u32) -> String {
    match minutes {
        ..60 => format!("{minutes}m"),
        _ if minutes.is_multiple_of(1_440) => format!("{}d", minutes / 1_440),
        _ if minutes.is_multiple_of(60) && minutes < 1_440 => format!("{}h", minutes / 60),
        _ => units::span(u64::from(minutes) * 60),
    }
}

/// `15m, 1h`.
pub fn leads(minutes: &[u32]) -> String {
    let leads: Vec<String> = minutes.iter().copied().map(lead).collect();
    leads.join(", ")
}

pub fn events(count: usize) -> String {
    units::plural(count, "event", "events")
}

#[cfg(test)]
#[path = "words_test.rs"]
mod tests;
