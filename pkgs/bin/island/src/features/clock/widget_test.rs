use std::sync::Arc;

use chrono::{Days, Local, NaiveTime};

use super::*;
use crate::{
    features::clock::{
        about::About,
        cadence::Cadence,
        events::When,
        people::Reply,
        state::{Setting, Source},
        testing::plain,
    },
    theme::{GREEN, PEACH},
};

type Row = (String, String, Option<String>, Option<String>);

fn at(days: u64, hour: u32, minute: u32) -> i64 {
    View::today()
        .checked_add_days(Days::new(days))
        .unwrap()
        .and_time(NaiveTime::from_hms_opt(hour, minute, 0).unwrap())
        .and_local_timezone(Local)
        .earliest()
        .unwrap()
        .timestamp()
}

fn event(title: &str, from: i64, to: i64) -> Event {
    plain(title, When::Span(from, to))
}

fn calendar() -> Calendar {
    Calendar {
        events: vec![
            event("Review", at(0, 14, 0), at(0, 15, 0)),
            event("Gym", at(0, 17, 30), at(0, 18, 30)),
            event("Standup", at(1, 9, 30), at(1, 9, 45)),
        ],
        ..Calendar::default()
    }
}

fn source(name: &str, color: &'static str) -> Source {
    Source {
        key: format!("config:{name}"),
        name: name.to_owned(),
        color: Setting {
            value: color,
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
    }
}

fn rows(calendar: &Calendar, now: i64) -> Vec<Row> {
    agenda(calendar, now)
        .into_iter()
        .map(|row| {
            (
                row.time.to_string(),
                row.title.to_string(),
                row.tag.map(|tag| tag.to_string()),
                row.detail.map(|detail| detail.to_string()),
            )
        })
        .collect()
}

fn entry(time: &str, title: &str, tag: Option<&str>, detail: Option<&str>) -> Row {
    (
        time.to_owned(),
        title.to_owned(),
        tag.map(str::to_owned),
        detail.map(str::to_owned),
    )
}

#[test]
fn lists_the_event_under_way_then_the_next() {
    let calendar = calendar();
    assert_eq!(
        rows(&calendar, at(0, 14, 35)),
        [
            entry(
                "14:00",
                "Review",
                Some("now"),
                Some("14:00 – 15:00 · 25m left")
            ),
            entry("17:30", "Gym", None, Some("17:30 – 18:30 · in 2h 55m")),
        ]
    );
    assert_eq!(
        rows(&calendar, at(0, 15, 35)),
        [entry(
            "17:30",
            "Gym",
            None,
            Some("17:30 – 18:30 · in 1h 55m")
        )]
    );
    assert_eq!(
        rows(&calendar, at(0, 19, 0)),
        [entry(
            "09:30",
            "Standup",
            None,
            Some("Tomorrow · 09:30 – 09:45 · in 14h 30m")
        )]
    );
}

#[test]
fn a_later_event_names_its_date() {
    let calendar = Calendar {
        events: vec![event("Dentist", at(3, 10, 0), at(3, 11, 0))],
        ..Calendar::default()
    };
    let today = View::today();
    let day = words::day(today.checked_add_days(Days::new(3)).unwrap(), today);
    assert_eq!(
        rows(&calendar, at(0, 9, 0)),
        [entry(
            "10:00",
            "Dentist",
            None,
            Some(&format!("{day} · 10:00 – 11:00 · in 3d 1h"))
        )]
    );
}

#[test]
fn whole_days_lead_and_rows_take_their_calendar_color() {
    let today = View::today();
    let mut review = event("Review", at(0, 14, 0), at(0, 15, 0));
    review.location = Some("Room 3, Main Street 12, Springfield, Somewhere Far".to_owned());
    review.calendar = 1;
    let mut holiday = event("Holiday", 0, 0);
    holiday.when = When::Days(today, today);
    let calendar = Calendar {
        calendars: vec![source("Home", "peach"), source("Work", "green")],
        events: vec![review, holiday],
        ..Calendar::default()
    };
    assert_eq!(
        rows(&calendar, at(0, 9, 0)),
        [
            entry("All day", "Holiday", None, None),
            entry(
                "14:00",
                "Review",
                None,
                Some("14:00 – 15:00 · Room 3 · in 5h 0m")
            ),
        ]
    );
    let colors: Vec<u32> = agenda(&calendar, at(0, 9, 0))
        .iter()
        .map(|row| row.color)
        .collect();
    assert_eq!(colors, [PEACH, GREEN]);
}

#[test]
fn says_what_sets_events_apart_and_leaves_out_declined_ones() {
    let today = View::today();
    let mut review = event("Review", at(0, 14, 0), at(0, 15, 0));
    review.reply = Some(Reply::Tentative);
    review.about = Arc::new(About {
        repeats: Some(Cadence::endless("Every week")),
        ..About::default()
    });
    let mut gym = event("Gym", at(0, 13, 0), at(0, 13, 30));
    gym.reply = Some(Reply::Declined);
    let mut holiday = event("Holiday", 0, 0);
    holiday.when = When::Days(today, today);
    holiday.free = true;
    let mut fair = holiday.clone();
    fair.reply = Some(Reply::Declined);
    let calendar = Calendar {
        events: vec![gym, review, holiday, fair],
        ..Calendar::default()
    };
    assert_eq!(
        rows(&calendar, at(0, 9, 0)),
        [
            entry("All day", "Holiday", None, Some("Free")),
            entry(
                "14:00",
                "Review",
                None,
                Some("14:00 – 15:00 · Tentative · Repeats · in 5h 0m")
            ),
        ]
    );
}

#[test]
fn says_nothing_when_turned_off() {
    let calendar = Calendar {
        next_event_tip: false,
        ..calendar()
    };
    assert!(agenda(&calendar, at(0, 14, 35)).is_empty());
}
