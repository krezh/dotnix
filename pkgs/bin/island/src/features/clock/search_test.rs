use std::sync::Arc;

use super::*;
use crate::features::clock::{about::About, events::When, testing::plain};

fn event(key: &str, title: &str, at: i64) -> Event {
    Event {
        key: key.to_owned(),
        ..plain(title, When::Span(at, at + 10))
    }
}

fn calendar(events: Vec<Event>) -> Calendar {
    Calendar {
        events,
        ..Calendar::default()
    }
}

#[test]
fn nothing_typed_finds_nothing() {
    let calendar = calendar(vec![event("a|1", "Gym", 0)]);
    assert_eq!(find(&calendar, "  ", 0), None);
    assert_eq!(find(&calendar, "swim", 0).unwrap().count(), 0);
}

#[test]
fn every_word_is_looked_for_everywhere() {
    let mut review = event("a|1", "Design Review", 100);
    review.location = Some("Studio".to_owned());
    review.description = Some("Bring the mockups".to_owned());
    review.about = Arc::new(About {
        organizer: Some(Person {
            name: Some("Åsa Berg".to_owned()),
            email: None,
        }),
        ..About::default()
    });
    let calendar = calendar(vec![review, event("b|1", "Lunch", 200)]);
    for query in ["review", "STUDIO design", "mock", "åsa", "design berg"] {
        assert_eq!(
            find(&calendar, query, 0).unwrap().upcoming,
            ["a|1"],
            "{query}"
        );
    }
    assert_eq!(find(&calendar, "design lunch", 0).unwrap().count(), 0);
}

#[test]
fn a_repeating_event_is_listed_once_to_come_and_once_past() {
    let calendar = calendar(vec![
        event("gym|1", "Gym", 0),
        event("gym|2", "Gym", 100),
        event("old|1", "Gym shoes", 110),
        event("gym|3", "Gym", 200),
        event("gym|4", "Gym", 300),
    ]);
    let found = find(&calendar, "gym", 205).unwrap();
    assert_eq!(found.upcoming, ["gym|3"]);
    assert_eq!(found.past, ["old|1", "gym|2"]);
    assert_eq!(found.events.len(), 5);
}
