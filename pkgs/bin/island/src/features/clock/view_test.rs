use std::sync::Arc;

use chrono::{Datelike, Months};

use super::*;
use crate::features::clock::state::{Adding, Calendar};

#[test]
fn picking_a_day_in_another_month_shows_that_month() {
    let mut view = View::default();
    let later = View::today()
        .with_day(1)
        .unwrap()
        .checked_add_months(Months::new(2))
        .unwrap();
    view.pick(later);
    assert_eq!(view.offset, 2);
    assert_eq!(view.day(), later);
    view.back_to_today();
    assert_eq!(view.day(), View::today());
    assert_eq!(view.offset, 0);
}

fn state(pasted: Option<(u64, &str)>, added: u64) -> State {
    State {
        minute: 0,
        calendar: Arc::new(Calendar {
            pasted: pasted.map(|(number, text)| (number, text.to_owned())),
            adding: Adding {
                added,
                ..Adding::default()
            },
            ..Calendar::default()
        }),
    }
}

#[test]
fn pasted_text_goes_into_the_field_once() {
    let mut view = View {
        field: Field::Link,
        ..View::default()
    };
    view.sync(&state(Some((1, " webcal://example.com/a.ics\n")), 0), false);
    view.sync(&state(Some((1, " webcal://example.com/a.ics\n")), 0), false);
    assert_eq!(view.link, "webcal://example.com/a.ics");
}

#[test]
fn a_calendar_added_clears_the_fields() {
    let mut view = View {
        link: "https://example.com/a.ics".to_owned(),
        name: "Work".to_owned(),
        field: Field::Name,
        ..View::default()
    };
    view.sync(&state(None, 1), false);
    assert!(view.link.is_empty() && view.name.is_empty());
    assert_eq!(view.field, Field::None);
}

#[test]
fn toggling_an_event_queues_its_details_for_measure_without_sync() {
    use crate::features::Local;

    let mut view = View::default();
    view.toggle("event-a", Some("Notes".to_owned()), true);
    assert_eq!(
        view.details,
        vec![("event-a".to_owned(), Some("Notes".to_owned()), true)]
    );

    let lines = |_: &str, _: f32, _: f32| 1;
    assert!(view.measure(&Measure::new(&lines)));
    assert!(view.unfolding("event-a").is_some());

    view.toggle("event-b", None, true);
    assert_eq!(view.details.len(), 2);
    assert!(view.measure(&Measure::new(&lines)));
    assert!(view.unfolding("event-b").is_some());

    view.toggle("event-b", None, true);
    assert_eq!(view.opened, None);
    assert_eq!(view.details, vec![("event-b".to_owned(), None, true)]);
}
