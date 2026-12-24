//! What a feed says of itself: its name, what it is for, its color and how often to fetch it.

use std::time::Duration;

use icalendar::Calendar as Feed;

use super::{
    events::{duration, plain},
    extras,
    values::one_line,
};

/// Longer descriptions are cut, in characters.
const MOST_ABOUT: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    pub name: Option<String>,
    pub about: Option<String>,
    /// The name in the palette nearest its own.
    pub color: Option<&'static str>,
    pub every: Option<Duration>,
}

fn shortened(text: String) -> String {
    match text.char_indices().nth(MOST_ABOUT) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text,
    }
}

impl Meta {
    pub fn of(feed: &Feed) -> Self {
        let every = ["REFRESH-INTERVAL", "X-PUBLISHED-TTL"]
            .into_iter()
            .filter_map(|name| duration(feed.property_value(name)?))
            .find_map(|seconds| u64::try_from(seconds).ok().filter(|seconds| *seconds > 0));
        Self {
            name: feed.get_name().and_then(one_line),
            about: feed
                .get_description()
                .and_then(|text| one_line(&plain(text)))
                .map(shortened),
            color: ["COLOR", "X-APPLE-CALENDAR-COLOR"]
                .into_iter()
                .find_map(|name| extras::nearest(feed.property_value(name)?)),
            every: every.map(Duration::from_secs),
        }
    }

    /// What this leaves out, taken from `other`.
    pub fn or(self, other: Self) -> Self {
        Self {
            name: self.name.or(other.name),
            about: self.about.or(other.about),
            color: self.color.or(other.color),
            every: self.every.or(other.every),
        }
    }
}

#[cfg(test)]
#[path = "meta_test.rs"]
mod tests;
