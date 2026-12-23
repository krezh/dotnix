use chrono::{DateTime, Days, Local, NaiveTime, TimeDelta};

#[derive(Clone, Debug, PartialEq)]
pub struct Since {
    pub text: String,
    pub micros: Option<i64>,
}

fn span(text: &str) -> Option<TimeDelta> {
    let text = text.strip_suffix("ago").unwrap_or(text).trim();
    let text = text.strip_prefix('-').unwrap_or(text);
    let digits = text.trim_end_matches(|char: char| !char.is_ascii_digit());
    let count: i64 = digits.parse().ok()?;
    match text[digits.len()..].trim() {
        "s" => TimeDelta::try_seconds(count),
        "m" | "min" => TimeDelta::try_minutes(count),
        "h" => TimeDelta::try_hours(count),
        "d" => TimeDelta::try_days(count),
        "w" => TimeDelta::try_weeks(count),
        _ => None,
    }
}

fn midnight(now: DateTime<Local>, days: u64) -> Option<DateTime<Local>> {
    now.date_naive()
        .checked_sub_days(Days::new(days))?
        .and_time(NaiveTime::MIN)
        .and_local_timezone(Local)
        .earliest()
}

pub fn since(text: &str, now: DateTime<Local>) -> Since {
    let at = match text.trim() {
        "today" => midnight(now, 0),
        "yesterday" => midnight(now, 1),
        text => span(text).and_then(|span| now.checked_sub_signed(span)),
    };
    match at {
        Some(at) => Since {
            text: format!("@{}", at.timestamp()),
            micros: Some(at.timestamp_micros()),
        },
        None => Since {
            text: text.to_owned(),
            micros: None,
        },
    }
}

#[cfg(test)]
#[path = "when_test.rs"]
mod tests;
