//! How often an event repeats, in words, from its `RRULE`.

use std::collections::HashMap;

use chrono::{Datelike, Month, NaiveDate, Weekday};

use crate::units;

const WEEK: [(&str, Weekday, &str); 7] = [
    ("MO", Weekday::Mon, "Monday"),
    ("TU", Weekday::Tue, "Tuesday"),
    ("WE", Weekday::Wed, "Wednesday"),
    ("TH", Weekday::Thu, "Thursday"),
    ("FR", Weekday::Fri, "Friday"),
    ("SA", Weekday::Sat, "Saturday"),
    ("SU", Weekday::Sun, "Sunday"),
];

/// How often an event repeats, and when that ends, if it does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cadence {
    /// `Every 2 weeks on Monday and Thursday`.
    pub often: String,
    /// `Until 24 Dec 2026` or `10 times`.
    pub ends: Option<String>,
}

impl Cadence {
    pub fn endless(often: impl Into<String>) -> Self {
        Self {
            often: often.into(),
            ends: None,
        }
    }
}

/// A day of `BYDAY`, such as `-1FR`: which one, and its place in [`WEEK`].
type Day = (Option<i32>, usize);

struct Rule<'a>(HashMap<String, &'a str>);

impl Rule<'_> {
    fn text(&self, key: &str) -> Option<&str> {
        self.0.get(key).copied()
    }

    /// The one number a part holds; `None` when it holds more.
    fn number(&self, key: &str) -> Option<i32> {
        self.text(key)?.parse().ok()
    }

    fn days(&self) -> Vec<Day> {
        let mut days: Vec<Day> = self
            .text("BYDAY")
            .into_iter()
            .flat_map(|days| days.split(','))
            .filter_map(|day| {
                let day = day.trim();
                let (which, name) = day.split_at_checked(day.len().checked_sub(2)?)?;
                let index = WEEK.iter().position(|(code, ..)| *code == name)?;
                Some((which.parse().ok(), index))
            })
            .collect();
        days.sort_by_key(|(_, index)| *index);
        days
    }
}

/// `1st`, `22nd`, `13th`.
fn ordinal(number: i32) -> String {
    let ending = match (number % 10, number % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{number}{ending}")
}

fn place(which: i32) -> Option<&'static str> {
    Some(match which {
        1 => "first",
        2 => "second",
        3 => "third",
        4 => "fourth",
        5 => "fifth",
        -1 => "last",
        -2 => "second to last",
        _ => return None,
    })
}

fn workdays(days: &[Day]) -> bool {
    days.iter()
        .map(|(_, index)| *index)
        .eq([0, 1, 2, 3, 4].into_iter())
}

fn day_names(days: &[Day]) -> String {
    if workdays(days) {
        return "weekdays".to_owned();
    }
    let names: Vec<&str> = days.iter().map(|(_, index)| WEEK[*index].2).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// Such as `the last Friday`, for a rule that picks one day of a month by its weekday.
fn nth_weekday(rule: &Rule<'_>, days: &[Day]) -> Option<String> {
    let set = rule.number("BYSETPOS");
    let (which, name) = match days {
        [(which, index)] => (which.or(set)?, WEEK[*index].2),
        days if workdays(days) => (set?, "weekday"),
        _ => return None,
    };
    Some(format!("the {} {name}", place(which)?))
}

fn in_month(rule: &Rule<'_>, days: &[Day], start: NaiveDate) -> Option<String> {
    if !days.is_empty() {
        return nth_weekday(rule, days);
    }
    match rule.text("BYMONTHDAY") {
        None => Some(format!("the {}", ordinal(start.day().cast_signed()))),
        Some("-1") => Some("the last day".to_owned()),
        Some(_) => rule
            .number("BYMONTHDAY")
            .filter(|day| *day > 0)
            .map(|day| format!("the {}", ordinal(day))),
    }
}

fn in_year(rule: &Rule<'_>, days: &[Day], start: NaiveDate) -> Option<String> {
    if rule.text("BYWEEKNO").is_some() || rule.text("BYYEARDAY").is_some() {
        return None;
    }
    let month = match rule.text("BYMONTH") {
        None if days.is_empty() => u8::try_from(start.month()).ok()?,
        None => return None,
        Some(_) => u8::try_from(rule.number("BYMONTH")?).ok()?,
    };
    let month = Month::try_from(month).ok()?.name();
    if !days.is_empty() {
        return Some(format!("{} of {month}", nth_weekday(rule, days)?));
    }
    let day = match rule.text("BYMONTHDAY") {
        None => start.day().cast_signed(),
        Some(_) => rule.number("BYMONTHDAY").filter(|day| *day > 0)?,
    };
    Some(format!("{day} {month}"))
}

/// Its end is read as wall time. A rule with more to it than words can say shortly says only how
/// often.
pub fn of(rule: &str, start: NaiveDate) -> Cadence {
    let upper = rule.to_ascii_uppercase();
    let rule = Rule(
        upper
            .split(';')
            .filter_map(|part| part.split_once('='))
            .map(|(key, value)| (key.trim().to_owned(), value.trim()))
            .collect(),
    );
    let interval = rule.number("INTERVAL").unwrap_or(1).max(1);
    let days = rule.days();
    let every = |unit: &str| {
        if interval == 1 {
            format!("Every {unit}")
        } else {
            format!("Every {interval} {unit}s")
        }
    };
    let on = |unit: &str, detail: Option<String>| match detail {
        Some(detail) => format!("{} on {detail}", every(unit)),
        None => every(unit),
    };
    let weekly = |days: &[Day]| {
        if interval == 1 && workdays(days) {
            "Every weekday".to_owned()
        } else if interval == 1 {
            format!("Every {}", day_names(days))
        } else {
            on("week", Some(day_names(days)))
        }
    };
    let often = match rule.text("FREQ").unwrap_or_default() {
        "DAILY" if interval == 1 && !days.is_empty() => weekly(&days),
        "DAILY" => every("day"),
        "WEEKLY" if days.is_empty() => {
            weekly(&[(None, start.weekday().num_days_from_monday() as usize)])
        }
        "WEEKLY" => weekly(&days),
        "MONTHLY" => on("month", in_month(&rule, &days, start)),
        "YEARLY" => on("year", in_year(&rule, &days, start)),
        "HOURLY" => every("hour"),
        "MINUTELY" => every("minute"),
        "SECONDLY" => every("second"),
        _ => "Repeats".to_owned(),
    };
    let until = rule.text("UNTIL").and_then(super::zones::wall);
    let ends = until
        .map(|end| end.format("Until %-d %b %Y").to_string())
        .or_else(|| {
            let count = rule.number("COUNT")?;
            Some(units::plural(i64::from(count), "time", "times"))
        });
    Cadence { often, ends }
}

#[cfg(test)]
#[path = "cadence_test.rs"]
mod tests;
