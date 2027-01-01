//! Days and times as the calendar's settings write them: `monday`, `10m` or `1h` before an event,
//! and `09:00`.

use chrono::{NaiveTime, Weekday};
use serde::{Deserialize, Deserializer, de::Error as _};

use crate::limits::read_as;

/// The minutes in `10m`, `1h`, `1d` or `1w`.
struct Minutes(u32);

impl<'de> Deserialize<'de> for Minutes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        read_as(deserializer, |text| {
            minutes(text)
                .map(Self)
                .ok_or_else(|| format!("must be a time such as 10m, 1h or 1d, got {text:?}"))
        })
    }
}

fn minutes(text: &str) -> Option<u32> {
    let text = text.trim();
    let (count, minutes) = [("m", 1), ("h", 60), ("d", 1_440), ("w", 10_080)]
        .into_iter()
        .find_map(|(unit, minutes)| Some((text.strip_suffix(unit)?, minutes)))?;
    count.trim().parse::<u32>().ok()?.checked_mul(minutes)
}

fn all<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u32>, D::Error> {
    let all = Vec::<Minutes>::deserialize(deserializer)?;
    Ok(all.into_iter().map(|Minutes(minutes)| minutes).collect())
}

/// How long before an event, in minutes: at least one, the shortest first.
pub fn before<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Vec<u32>>, D::Error> {
    let mut times = all(deserializer)?;
    if times.is_empty() {
        return Err(D::Error::custom(
            "needs a time; enable = false turns reminders off",
        ));
    }
    times.sort_unstable();
    times.dedup();
    Ok(Some(times))
}

/// How long to put something off, in minutes, as they are given.
pub fn snoozes<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Vec<u32>>, D::Error> {
    let times = all(deserializer)?;
    if times.contains(&0) {
        return Err(D::Error::custom("must be longer than no time"));
    }
    Ok(Some(times))
}

pub fn weekday<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Weekday>, D::Error> {
    read_as(deserializer, |name| {
        name.trim()
            .parse()
            .map(Some)
            .map_err(|_| format!("must be a day such as monday, got {name:?}"))
    })
}

pub fn time_of_day<'de, D: Deserializer<'de>>(deserializer: D) -> Result<NaiveTime, D::Error> {
    read_as(deserializer, |text| {
        NaiveTime::parse_from_str(text.trim(), "%H:%M")
            .map_err(|_| format!("must be a time such as 09:00, got {text:?}"))
    })
}
