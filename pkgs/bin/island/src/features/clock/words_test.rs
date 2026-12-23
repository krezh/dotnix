use chrono::{Local, NaiveDate, TimeZone};

use super::*;
use crate::features::clock::{events::When, testing::plain};

fn at(day: u32, hour: u32, minute: u32) -> i64 {
    Local
        .with_ymd_and_hms(2026, 11, day, hour, minute, 0)
        .earliest()
        .unwrap()
        .timestamp()
}

fn event(when: When) -> Event {
    plain("", when)
}

#[test]
fn hours_of_timed_and_whole_day_events() {
    assert_eq!(
        hours(&event(When::Span(at(30, 14, 0), at(30, 15, 0)))),
        "14:00 – 15:00"
    );
    let day = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
    assert_eq!(hours(&event(When::Days(day, day))), "All day");
    assert_eq!(
        hours(&event(When::Span(at(29, 23, 0), at(30, 1, 0)))),
        "Sun 23:00 – Mon 01:00"
    );
    assert_eq!(
        hours(&event(When::Span(at(27, 18, 0), at(29, 0, 0)))),
        "Fri 18:00 – Sun 00:00"
    );
}

#[test]
fn multi_day_progress_counts_each_day() {
    let first = NaiveDate::from_ymd_opt(2026, 11, 23).unwrap();
    let last = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
    let trip = event(When::Days(first, last));
    assert_eq!(day_progress(&trip, first).as_deref(), Some("Day 1 of 4"));
    assert_eq!(
        day_progress(&trip, first + chrono::Duration::days(1)).as_deref(),
        Some("Day 2 of 4")
    );
    assert_eq!(day_progress(&trip, last).as_deref(), Some("Day 4 of 4"));
    assert_eq!(day_progress(&trip, last.succ_opt().unwrap()), None);

    let single = event(When::Days(first, first));
    assert_eq!(day_progress(&single, first), None);

    let timed = event(When::Span(at(23, 22, 0), at(24, 2, 0)));
    assert_eq!(day_progress(&timed, first), None);
}

#[test]
fn how_soon() {
    assert_eq!(until(at(30, 17, 30), at(30, 14, 35)), "in 2h 55m");
    assert_eq!(until(at(30, 14, 0), at(30, 14, 35)), "now");
}

#[test]
fn leads_drop_what_is_zero() {
    assert_eq!([10, 60, 90].map(lead), ["10m", "1h", "1h 30m"]);
    assert_eq!([1_440, 2_160].map(lead), ["1d", "1d 12h"]);
}

#[test]
fn days_near_today() {
    let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
    assert_eq!(near(today.succ_opt().unwrap(), today), Some("Tomorrow"));
    assert_eq!(near(today + chrono::Duration::days(3), today), None);
    assert_eq!(long_day(today), "Monday 30 November");
}

#[test]
fn days_name_their_date_past_tomorrow() {
    let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
    assert_eq!(day(today, today), "Today");
    assert_eq!(day(today + chrono::Duration::days(1), today), "Tomorrow");
    assert_eq!(
        day(today + chrono::Duration::days(3), today),
        "Thursday 3 December"
    );
    assert_eq!(
        day(today + chrono::Duration::days(40), today),
        "Saturday 9 January 2027"
    );
}

#[test]
fn dated_names_the_year_only_far_away() {
    let day = |year| NaiveDate::from_ymd_opt(year, 11, 25).unwrap();
    let event = |from, to| crate::features::clock::testing::plain("Trip", When::Days(from, to));
    assert_eq!(
        dated(&event(day(2026), day(2026)), day(2026)),
        "Wed 25 Nov, all day"
    );
    assert_eq!(
        dated(&event(day(2026), day(2026)), day(2025)),
        "Wed 25 Nov 2026, all day"
    );
    let next = day(2026).succ_opt().unwrap();
    assert_eq!(
        dated(&event(day(2026), next), day(2026)),
        "Wed 25 Nov – Thu 26 Nov"
    );
}

#[test]
fn every_says_how_often() {
    assert_eq!(every(900), "15 minutes");
    assert_eq!(every(3_600), "hour");
    assert_eq!(every(21_600), "6 hours");
}
