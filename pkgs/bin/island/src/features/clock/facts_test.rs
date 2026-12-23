use std::sync::Arc;

use super::*;
use crate::features::clock::{
    about::About,
    cadence::Cadence,
    events::When,
    people::{Person, Role},
    place::Place,
    testing::plain,
};

fn day(month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, month, day).unwrap()
}

fn event(first: NaiveDate, last: NaiveDate, about: About) -> Event {
    Event {
        key: "k".to_owned(),
        about: Arc::new(about),
        ..plain("Event", When::Days(first, last))
    }
}

fn guest(reply: Reply) -> Guest {
    Guest {
        person: Person {
            name: Some("Alex".to_owned()),
            email: None,
        },
        role: Role::Required,
        reply,
    }
}

#[test]
fn days_share_what_they_have_in_common() {
    let when = |first, last, today| super::when(&event(first, last, About::default()), today);
    let today = day(12, 1);
    assert_eq!(
        when(day(12, 23), day(12, 23), today),
        "Wednesday 23 December"
    );
    assert_eq!(
        when(day(12, 21), day(12, 25), today),
        "Monday 21 – Friday 25 December"
    );
    assert_eq!(
        when(day(11, 30), day(12, 1), today),
        "Monday 30 November – Tuesday 1 December"
    );
    let next_year = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
    assert_eq!(
        when(day(12, 23), day(12, 23), next_year),
        "Wednesday 23 December 2026"
    );
}

#[test]
fn a_place_is_its_name_then_its_address() {
    let mut held = event(day(12, 23), day(12, 23), About::default());
    assert_eq!(place(&held), None);
    held.location = Some("Studio Nord, Sveavägen 44, Stockholm".to_owned());
    let split = Some((
        "Studio Nord".to_owned(),
        "Sveavägen 44, Stockholm".to_owned(),
    ));
    assert_eq!(place(&held), split);
    held.about = Arc::new(About {
        place: Some(Place {
            name: Some("Studio Nord".to_owned()),
            ..Place::default()
        }),
        ..About::default()
    });
    assert_eq!(place(&held), split);
}

#[test]
fn when_repeats_end_goes_under_how_often() {
    let mut ending = event(
        day(12, 23),
        day(12, 23),
        About {
            repeats: Some(Cadence {
                often: "Every day".to_owned(),
                ends: Some("5 times".to_owned()),
            }),
            ..About::default()
        },
    );
    let note = |event: &Event| of(event, PEACH, day(12, 23)).remove(1).note;
    assert_eq!(note(&ending), "5 times");
    ending.changed = true;
    assert_eq!(note(&ending), "5 times · this one was changed");
}

#[test]
fn only_what_an_event_has_is_said() {
    let plain = event(day(12, 23), day(12, 23), About::default());
    assert_eq!(of(&plain, PEACH, day(12, 23)).len(), 1);

    let mut asked = event(
        day(12, 23),
        day(12, 23),
        About {
            guests: vec![
                guest(Reply::Waiting),
                guest(Reply::Accepted),
                guest(Reply::Accepted),
            ],
            repeats: Some(Cadence::endless("Every week")),
            ..About::default()
        },
    );
    asked.changed = true;
    let said = |event: &Event| -> Vec<(String, String)> {
        of(event, PEACH, day(12, 23))
            .into_iter()
            .skip(1)
            .map(|fact| (fact.title, fact.note))
            .collect()
    };
    let entry = |title: &str, note: &str| (title.to_owned(), note.to_owned());
    assert_eq!(
        said(&asked),
        [
            entry("Every week", "This one was changed"),
            entry("3 guests", "2 going, 1 no reply"),
        ]
    );
    asked.reply = Some(Reply::Accepted);
    assert_eq!(
        said(&asked)[1],
        entry("You accepted", "3 guests · 2 going, 1 no reply")
    );
}
