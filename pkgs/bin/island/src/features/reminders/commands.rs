use chrono::{Local, NaiveDate, NaiveTime, TimeZone};

use crate::{
    control::{Command, Group, Takes, Value, form},
    features::notice::BODY_MOST,
};

pub(super) const CONTROLS: &[Command] = &[Command {
    name: "remind",
    about: "Schedule a reminder. Due reminders reappear on startup until dismissed.",
    group: Group::Notifications,
    takes: Takes::Forms {
        forms: &[
            form(
                "in",
                Value::Arguments {
                    positions: &["duration"],
                    text: Some("message"),
                },
                "After a number of seconds, minutes, hours or days (s, m, h, d)",
            ),
            form(
                "at",
                Value::Arguments {
                    positions: &["time"],
                    text: Some("message"),
                },
                "At the next local HH:MM, optionally preceded by YYYY-MM-DD",
            ),
            form(
                "list",
                Value::Nothing,
                "List scheduled and undismissed reminders in time order",
            ),
            form(
                "cancel",
                Value::Arguments {
                    positions: &["id"],
                    text: None,
                },
                "Cancel a pending reminder",
            ),
        ],
        bare: Some("List pending reminders"),
    },
    examples: &[
        "island ctl remind in 20m \"Check the oven\"",
        "island ctl remind in 1h -- Check the --json output",
        "island ctl remind at 14:30 Call John",
        "island ctl remind at 2030-05-01 09:00 Call Sam",
        "island ctl remind list",
        "island ctl remind cancel 3",
    ],
}];

#[derive(Debug, PartialEq)]
pub(super) enum Request {
    Add { due_ms: i64, message: String },
    List,
    Cancel(i64),
}

fn after(value: &str, now: i64) -> Option<i64> {
    let factor = match value.as_bytes().last()? {
        b's' => 1000,
        b'm' => 60_000,
        b'h' => 3_600_000,
        b'd' => 86_400_000,
        _ => return None,
    };
    let count = value[..value.len() - 1].parse::<i64>().ok()?;
    now.checked_add(count.checked_mul(factor)?)
}

fn at(zone: &impl TimeZone, date: Option<&str>, clock: &str, now: i64) -> Result<i64, String> {
    let clock = NaiveTime::parse_from_str(clock, "%H:%M").map_err(|_| "expected HH:MM")?;
    let day = match date {
        Some(day) => {
            NaiveDate::parse_from_str(day, "%Y-%m-%d").map_err(|_| "expected YYYY-MM-DD")?
        }
        None => {
            let local = zone
                .timestamp_millis_opt(now)
                .single()
                .ok_or("invalid current time")?;
            let today = local.date_naive();
            if clock > local.time() {
                today
            } else {
                today.succ_opt().ok_or("invalid date")?
            }
        }
    };
    let instant = zone
        .from_local_datetime(&day.and_time(clock))
        .single()
        .ok_or("ambiguous or nonexistent local time, use a duration instead")?;
    Ok(instant.timestamp_millis())
}

pub(super) fn parse(args: &[&str], now: i64) -> Result<Request, String> {
    let (due_ms, words) = match args {
        ["remind"] | ["remind", "list"] => return Ok(Request::List),
        ["remind", "cancel", id] => {
            return id
                .parse::<i64>()
                .ok()
                .filter(|id| *id > 0)
                .map(Request::Cancel)
                .ok_or_else(|| "expected a positive reminder ID".into());
        }
        ["remind", "in", value, words @ ..] => (
            after(value, now).ok_or("expected a duration like 20m")?,
            words,
        ),
        ["remind", "at", day, clock, words @ ..] if day.contains('-') => {
            (at(&Local, Some(day), clock, now)?, words)
        }
        ["remind", "at", clock, words @ ..] => (at(&Local, None, clock, now)?, words),
        _ => return Err("see island ctl remind --help".into()),
    };
    if due_ms <= now || Local.timestamp_millis_opt(due_ms).single().is_none() {
        return Err("choose a valid future time".into());
    }
    let message = words.join(" ");
    if message.trim().is_empty() || message.len() > BODY_MOST {
        return Err(format!("expected a message of 1 to {BODY_MOST} bytes"));
    }
    Ok(Request::Add { due_ms, message })
}

#[cfg(test)]
#[path = "commands_test.rs"]
mod tests;
