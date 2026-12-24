//! Events for tests: one read from the lines of its `VEVENT`, and one with nothing set.

use std::sync::Arc;

use icalendar::{Calendar, Event};

use super::{
    events::{self, When},
    state,
};

pub fn feed(lines: &str) -> String {
    format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:test\n{lines}\nEND:VEVENT\nEND:VCALENDAR")
}

pub fn event(lines: &str) -> Event {
    let feed: Calendar = events::parse(&feed(lines)).unwrap();
    feed.events().next().unwrap().clone()
}

/// Its title is its key too.
pub fn plain(title: &str, when: When) -> state::Event {
    state::Event {
        calendar: 0,
        key: title.to_owned(),
        title: title.to_owned(),
        location: None,
        description: None,
        when,
        zone: None,
        changed: false,
        reply: None,
        about: Arc::default(),
        alarms: Arc::default(),
        tentative: false,
        free: false,
    }
}
