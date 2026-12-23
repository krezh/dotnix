use std::sync::Arc;

use chrono::{Datelike, Months};

use super::*;
use crate::features::{
    Local as _,
    clock::{
        events::When,
        form::How,
        state::{Calendar, Check, Event, Own, Setting, SignedIn},
        testing::plain,
    },
};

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
    view.back_to_today(&Calendar::default());
    assert_eq!(view.day(), View::today());
    assert_eq!(view.offset, 0);
}

fn check(done: u64) -> Check {
    let mut check = Check::default();
    for _ in 0..done {
        check.finish();
    }
    check
}

fn state(pasted: Option<(u64, &str)>, added: u64) -> State {
    State {
        minute: 0,
        calendar: Arc::new(Calendar {
            pasted: pasted.map(|(number, text)| (number, text.to_owned())),
            adding: check(added),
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
        adding: Some(Add::Calendar),
        ..View::default()
    };
    view.sync(&state(None, 1), false);
    assert!(view.link.is_empty() && view.name.is_empty());
    assert_eq!(view.field, Field::None);
    assert_eq!(view.adding, None);
}

fn holding(keys: &[&str]) -> State {
    let today = View::today();
    let events = keys
        .iter()
        .map(|key| Event {
            key: (*key).to_owned(),
            ..plain("Event", When::Days(today, today))
        })
        .collect();
    State {
        minute: 0,
        calendar: Arc::new(Calendar {
            events,
            ..Calendar::default()
        }),
    }
}

#[test]
fn an_opened_event_never_takes_the_keyboard() {
    let mut view = View::default();
    view.open_event("a");
    assert!(!view.keyboard());
    assert_eq!(view.opened.as_deref(), Some("a"));
    view.back();
    assert_eq!(view.opened, None);
    assert_eq!(view.motion.closing.as_deref(), Some("a"));
}

#[test]
fn an_event_gone_from_its_calendar_closes() {
    let mut view = View::default();
    view.open_event("a");
    view.sync(&holding(&["a", "b"]), true);
    assert_eq!(view.opened.as_deref(), Some("a"));
    view.sync(&holding(&["b"]), true);
    assert_eq!(view.opened, None);
}

#[test]
fn one_row_is_open_at_a_time() {
    let mut view = View::default();
    view.toggle_row("a");
    view.toggle_row("b");
    assert_eq!(view.expanded.as_deref(), Some("b"));
    view.toggle_row("b");
    assert_eq!(view.expanded, None);
}

#[test]
fn adding_closes_the_open_row_and_opens_what_was_added() {
    let mut view = View::default();
    view.toggle_row("a");
    view.open_add(Add::Country);
    assert_eq!(view.expanded, None);
    assert_eq!(view.field, Field::Country);
    view.country_added("SE");
    assert_eq!(view.adding, None);
    assert_eq!(view.field, Field::None);
    assert_eq!(view.expanded, Some(country_key("SE")));
}

#[test]
fn opens_on_an_event_on_its_day() {
    let day = View::today().checked_add_months(Months::new(1)).unwrap();
    let mut view = View::default();
    view.toggle_row("a");
    view.show("calendars");
    view.show(&event_view(day, "config:Home: work|a:b|1"));
    assert_eq!(view.page, Page::Events);
    assert_eq!((view.day(), view.offset), (day, 1));
    assert_eq!(view.opened.as_deref(), Some("config:Home: work|a:b|1"));
    assert!((view.motion.open.value() - 1.0).abs() < f32::EPSILON);
    assert_eq!(view.motion.agenda_from, None);
    view.back();
    assert_eq!(view.day(), day);
}

#[test]
fn a_view_that_is_no_event_shows_the_events() {
    let mut view = View::default();
    view.show("event:someday:a");
    assert_eq!(view.opened, None);
    assert_eq!(view.page, Page::Events);
}

fn searched(view: &mut View, query: &str, calendar: &Calendar) {
    view.query = query.to_owned();
    view.typed(calendar);
}

fn settle(view: &mut View) {
    let mut now = std::time::Instant::now();
    for _ in 0..600 {
        now += std::time::Duration::from_millis(16);
        view.advance(0.016, now);
    }
}

fn planned() -> State {
    let today = View::today();
    let later = today.checked_add_months(Months::new(1)).unwrap();
    State {
        minute: 0,
        calendar: Arc::new(Calendar {
            events: vec![
                plain("Gym", When::Days(today, today)),
                plain("Gym again", When::Days(later, later)),
                plain("Lunch", When::Days(later, later)),
            ],
            ..Calendar::default()
        }),
    }
}

#[test]
fn a_result_opens_on_its_day_and_goes_back_to_the_results() {
    let state = planned();
    let calendar = &state.calendar;
    let mut view = View::default();
    view.sync(&state, false);
    view.field = Field::Search;
    assert!(view.typing());
    searched(&mut view, "gym", calendar);
    assert_eq!(view.found.as_ref().unwrap().count(), 2);
    view.step_chosen(1);
    view.step_chosen(1);
    view.step_chosen(1);
    assert_eq!(view.chosen.as_deref(), Some("Gym again"));
    view.open_chosen(calendar);
    assert_eq!(view.opened.as_deref(), Some("Gym again"));
    assert_eq!(view.offset, 1);
    assert_eq!(view.motion.agenda_from, None);
    assert!(!view.typing());
    view.back();
    assert!(view.found.is_some() && view.typing());
}

#[test]
fn enter_opens_the_first_result() {
    let state = planned();
    let mut view = View::default();
    view.sync(&state, false);
    searched(&mut view, "lunch", &state.calendar);
    view.open_chosen(&state.calendar);
    assert_eq!(view.opened.as_deref(), Some("Lunch"));
}

#[test]
fn a_day_clicked_ends_the_search_without_crossing_over() {
    let state = planned();
    let mut view = View::default();
    view.sync(&state, false);
    searched(&mut view, "lunch", &state.calendar);
    assert!(view.motion.fading(View::today()));
    view.choose(View::today(), &state.calendar);
    assert!(view.query.is_empty() && view.found.is_none());
    assert_eq!(view.motion.agenda_from, None);
    settle(&mut view);
    let lines: Vec<_> = view.motion.list.as_ref().unwrap().rows.iter().collect();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].line, list::Line::Event("Gym".to_owned()));
    assert_eq!(view.motion.grow(View::today()), 1.0);
    assert!(view.motion.is_settled());
}

#[test]
fn a_closed_panel_forgets_the_search() {
    let state = planned();
    let mut view = View::default();
    view.sync(&state, false);
    searched(&mut view, "lunch", &state.calendar);
    view.panel_closed();
    assert!(view.query.is_empty() && view.found.is_none() && view.motion.list.is_none());
    view.sync(&state, true);
    assert_eq!(view.motion.grow(View::today()), 1.0);
}

#[test]
fn text_pasted_into_the_search_searches() {
    let mut state = planned();
    Arc::make_mut(&mut state.calendar).pasted = Some((1, "lunch\n".to_owned()));
    let mut view = View {
        field: Field::Search,
        ..View::default()
    };
    view.sync(&state, true);
    assert_eq!(view.query, "lunch");
    assert_eq!(view.found.as_ref().unwrap().count(), 1);
}

fn added_here() -> (Source, Own) {
    let own = Own {
        link: "https://example.com/a.ics".to_owned(),
        every: None,
        login: Some(SignedIn::Password("ada".to_owned())),
    };
    let source = Source {
        key: "added:1".to_owned(),
        name: "Work".to_owned(),
        color: Setting::free("blue"),
        host: String::new(),
        about: None,
        own: Some(own.clone()),
        shown: Setting::free(true),
        synced: None,
        error: None,
        events: 0,
        reminders: Setting::default(),
    };
    (source, own)
}

#[test]
fn a_calendar_changed_folds_its_form_away() {
    let (source, own) = added_here();
    let mut view = View {
        page: Page::Calendars,
        ..View::default()
    };
    view.toggle_row(&source.key);
    view.edit(&source, &own);
    assert_eq!(view.field, Field::EditName);
    assert!(view.typing());
    let changed = State {
        minute: 0,
        calendar: Arc::new(Calendar {
            editing: check(1),
            ..Calendar::default()
        }),
    };
    view.sync(&changed, true);
    assert!(!view.editing && view.form.is_some());
    assert_eq!(view.field, Field::None);
    settle(&mut view);
    assert!(view.form.is_none());
    assert_eq!(view.expanded.as_deref(), Some("added:1"));
}

#[test]
fn closing_the_row_ends_the_change() {
    let (source, own) = added_here();
    let mut view = View::default();
    view.toggle_row(&source.key);
    view.edit(&source, &own);
    view.toggle_row(&source.key);
    assert!(!view.editing);
    assert_eq!(view.expanded, None);
}

#[test]
fn the_fields_for_signing_in_follow_the_choice() {
    let (source, own) = added_here();
    let mut view = View::default();
    view.edit(&source, &own);
    view.next_field(true);
    assert_eq!(view.field, Field::Secret);
    view.next_field(false);
    assert_eq!(view.field, Field::EditName);
    view.sign_in(How::Token);
    assert_eq!(view.field, Field::Secret);
    view.sign_in(How::None);
    view.field = Field::EditLink;
    view.next_field(false);
    assert_eq!(view.field, Field::EditName);
}

#[test]
fn a_link_turned_down_is_wrong_until_it_is_typed_in() {
    let mut view = View {
        field: Field::Link,
        ..View::default()
    };
    let mut adding = Check::default();
    adding.fail(Some(Fault::Link), "it is not a calendar".to_owned());
    assert!(view.wrong(Field::Link, Fault::Link, &adding));
    assert!(!view.wrong(Field::Secret, Fault::Secret, &adding));
    view.retype();
    assert!(!view.wrong(Field::Link, Fault::Link, &adding));
    view.retyped.clear();
    adding.start();
    assert!(!view.wrong(Field::Link, Fault::Link, &adding));
}
