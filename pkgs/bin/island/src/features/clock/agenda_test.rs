use chrono::NaiveDate;

use super::*;
use crate::features::clock::{
    events::When,
    people::Reply,
    state::{Setting, Source},
    testing::plain,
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
            about: None,
            own: None,
            shown: Setting {
                value: true,
                fixed: false,
            },
            synced: None,
            error: None,
            events: 0,
            reminders: Setting::default(),
        }],
        ..Calendar::default()
    }
}

fn event(when: When, tentative: bool, free: bool) -> Event {
    Event {
        key: "k".to_owned(),
        tentative,
        free,
        ..plain("Event", when)
    }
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
            &Listing::new(Some(first + chrono::Duration::days(1)), 0),
        ),
        "Day 2 of 4 · All day · Work · Tentative · Free"
    );
    assert_eq!(
        overline(
            &event(When::Days(first, first), false, false),
            &cal,
            &Listing::new(Some(first), 0)
        ),
        "All day · Work"
    );
}

#[test]
fn an_answer_shows_how_it_stands() {
    let day = NaiveDate::from_ymd_opt(2026, 11, 23).unwrap();
    let cal = calendar("Work");
    let mut event = event(When::Days(day, day), false, false);
    let mut said = |reply| {
        event.reply = Some(reply);
        (
            overline(&event, &cal, &Listing::new(Some(day), 0)),
            event.muted(0),
            event.unanswered(0),
        )
    };
    assert_eq!(
        said(Reply::Declined),
        ("All day · Work · Declined".to_owned(), true, false)
    );
    assert_eq!(
        said(Reply::Tentative),
        ("All day · Work · Tentative".to_owned(), true, false)
    );
    assert_eq!(
        said(Reply::Waiting),
        ("All day · Work".to_owned(), false, true)
    );
}
