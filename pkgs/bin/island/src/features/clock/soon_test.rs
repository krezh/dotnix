use super::*;
use crate::features::clock::{events::When, people::Reply, testing::plain};

const MINUTE: i64 = 60;

fn calendar(events: Vec<Event>) -> Calendar {
    Calendar {
        events,
        ..Calendar::default()
    }
}

fn words(calendar: &Calendar, now: i64) -> Option<String> {
    at(calendar, now).map(|soon| soon.words)
}

fn event(title: &str, from: i64, to: i64) -> Event {
    plain(title, When::Span(from * MINUTE, to * MINUTE))
}

#[test]
fn counts_down_to_the_start_and_then_to_the_end() {
    let calendar = calendar(vec![event("Review", 100, 130)]);
    assert_eq!(words(&calendar, 84 * MINUTE), None);
    assert_eq!(words(&calendar, 85 * MINUTE).unwrap(), "in 15m");
    assert_eq!(words(&calendar, 91 * MINUTE).unwrap(), "in 9m");
    assert_eq!(words(&calendar, 100 * MINUTE).unwrap(), "30m left");
    assert_eq!(words(&calendar, 129 * MINUTE).unwrap(), "1m left");
    assert_eq!(words(&calendar, 130 * MINUTE), None);
}

#[test]
fn the_next_to_start_comes_before_what_is_under_way() {
    let calendar = calendar(vec![
        event("Long", 0, 300),
        event("Short", 50, 110),
        event("Next", 100, 130),
    ]);
    assert_eq!(words(&calendar, 80 * MINUTE).unwrap(), "30m left");
    assert_eq!(words(&calendar, 90 * MINUTE).unwrap(), "in 10m");
}

#[test]
fn leaves_out_declined_and_whole_days() {
    let mut declined = event("Review", 100, 130);
    declined.reply = Some(Reply::Declined);
    let day = chrono::DateTime::from_timestamp(0, 0).unwrap().date_naive();
    let mut calendar = calendar(vec![declined, plain("Holiday", When::Days(day, day))]);
    assert_eq!(words(&calendar, 110 * MINUTE), None);
    calendar.events = vec![event("Review", 100, 130)];
    calendar.enabled = false;
    assert_eq!(words(&calendar, 110 * MINUTE), None);
}
