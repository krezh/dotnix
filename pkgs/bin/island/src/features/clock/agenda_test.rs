use chrono::NaiveDate;

use super::*;
use crate::features::clock::{
    events::When,
    state::{Setting, Source},
};

fn calendar(name: &str) -> Calendar {
    Calendar {
        calendars: vec![Source {
            key: format!("config:{name}"),
            name: name.to_owned(),
            color: Setting {
                value: "blue",
                fixed: false,
            },
            host: String::new(),
            config: true,
            shown: Setting {
                value: true,
                fixed: false,
            },
            synced: None,
            error: None,
            events: 0,
        }],
        ..Calendar::default()
    }
}

fn event(when: When, tentative: bool, free: bool) -> Event {
    Event {
        calendar: 0,
        key: "k".to_owned(),
        title: "Event".to_owned(),
        location: None,
        description: None,
        link: None,
        when,
        alarm: None,
        tentative,
        free,
    }
}

#[test]
fn maps_url_encodes_addresses() {
    assert_eq!(
        maps_url("Room 3, Main St & 5th Ave"),
        "https://www.openstreetmap.org/search?query=Room%203%2C%20Main%20St%20%26%205th%20Ave"
    );
}

#[test]
fn overline_includes_progress_and_flags() {
    let first = NaiveDate::from_ymd_opt(2026, 11, 23).unwrap();
    let last = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
    let cal = calendar("Work");
    assert_eq!(
        overline(
            &event(When::Days(first, last), true, true),
            &cal,
            first + chrono::Duration::days(1),
        ),
        "Day 2 of 4 · Mon 23 Nov – Thu 26 Nov · Work · Tentative · Free"
    );
    assert_eq!(
        overline(&event(When::Days(first, first), false, false), &cal, first),
        "All day · Work"
    );
}
