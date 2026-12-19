use chrono::{Local, NaiveDate, TimeZone};

use super::*;

fn at(day: u32, hour: u32, minute: u32) -> i64 {
    Local
        .with_ymd_and_hms(2026, 11, day, hour, minute, 0)
        .earliest()
        .unwrap()
        .timestamp()
}

fn event(title: &str, when: When) -> Event {
    Event {
        calendar: 0,
        key: title.to_owned(),
        title: title.to_owned(),
        location: None,
        description: None,
        link: None,
        when,
        alarm: None,
        tentative: false,
        free: false,
    }
}

#[test]
fn a_day_lists_whole_days_first_then_by_start() {
    let day = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
    let calendar = Calendar {
        events: vec![
            event("Gym", When::Span(at(30, 17, 30), at(30, 18, 30))),
            event("Review", When::Span(at(30, 14, 0), at(30, 15, 0))),
            event("Rent due", When::Days(day, day)),
            event("Yesterday", When::Span(at(29, 9, 0), at(29, 10, 0))),
        ],
        ..Calendar::default()
    };
    let titles: Vec<&str> = calendar.on(day).map(|event| event.title.as_str()).collect();
    assert_eq!(titles, ["Rent due", "Review", "Gym"]);
}

#[test]
fn ending_at_midnight_stays_on_its_day() {
    let late = event("Late", When::Span(at(29, 22, 0), at(30, 0, 0)));
    assert!(late.on(NaiveDate::from_ymd_opt(2026, 11, 29).unwrap()));
    assert!(!late.on(NaiveDate::from_ymd_opt(2026, 11, 30).unwrap()));
}

#[test]
fn the_event_under_way_comes_before_the_next() {
    let calendar = Calendar {
        events: vec![
            event("Gym", When::Span(at(30, 17, 30), at(30, 18, 30))),
            event("Review", When::Span(at(30, 14, 0), at(30, 15, 0))),
        ],
        ..Calendar::default()
    };
    let titles = |now| {
        let (current, next) = calendar.current_and_next(now);
        (
            current.map(|event| event.title.as_str()),
            next.map(|event| event.title.as_str()),
        )
    };
    assert_eq!(titles(at(30, 14, 35)), (Some("Review"), Some("Gym")));
    assert_eq!(titles(at(30, 15, 0)), (None, Some("Gym")));
    assert_eq!(titles(at(30, 19, 0)), (None, None));
}
