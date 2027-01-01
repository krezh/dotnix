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

/// A row's label, value, figure and the line under it.
type Said = (String, String, String, String);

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

fn listed(calendar: &Calendar, now: i64) -> Vec<Row> {
    let (days, events) = agenda(calendar, now);
    days.into_iter().chain(events).collect()
}

fn rows(calendar: &Calendar, now: i64) -> Vec<Said> {
    listed(calendar, now)
        .iter()
        .map(|row| {
            let end = row.end().map_or("", |figure| figure.text());
            said(row.label(), row.value(), end, row.under())
        })
        .collect()
}

fn said(label: &str, value: &str, end: &str, under: &str) -> Said {
    (label.into(), value.into(), end.into(), under.into())
}

#[test]
fn lists_the_event_under_way_then_the_next() {
    let calendar = calendar();
    assert_eq!(
        rows(&calendar, at(0, 14, 35)),
        [
            said("14:00", "Review", "25m left", "Until 15:00"),
            said("17:30", "Gym", "in 2h 55m", "Until 18:30"),
        ]
    );
    assert_eq!(
        rows(&calendar, at(0, 15, 35)),
        [said("17:30", "Gym", "in 1h 55m", "Until 18:30")]
    );
    assert_eq!(
        rows(&calendar, at(0, 19, 0)),
        [said(
            "09:30",
            "Standup",
            "in 14h 30m",
            "Tomorrow · Until 09:45"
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
        [said(
            "10:00",
            "Dentist",
            "in 3d 1h",
            &format!("{day} · Until 11:00")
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
            said("All day", "Holiday", "", ""),
            said("14:00", "Review", "in 5h 0m", "Until 15:00 · Room 3"),
        ]
    );
    let colors: Vec<u32> = listed(&calendar, at(0, 9, 0))
        .iter()
        .map(Row::color)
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
            said("All day", "Holiday", "", "Free"),
            said(
                "14:00",
                "Review",
                "in 5h 0m",
                "Until 15:00 · Tentative · Repeats"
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
    assert!(listed(&calendar, at(0, 14, 35)).is_empty());
}
