//! What a key does in the calendar panel: moving along what a search finds, and typing into its
//! fields.

use super::{
    calendars, holidays,
    runtime::{Clock, Request},
    state::State,
    view::{Field, View},
};
use crate::{
    components::input::{self, Edit},
    features::Outcome,
    key::Key,
};

pub fn press(clock: &Clock, state: &State, view: &mut View, key: &Key) -> Outcome {
    if !view.typing() {
        return if key.name == "escape" {
            Outcome::Close
        } else {
            Outcome::Open
        };
    }
    if key.control && key.name == "v" {
        clock.send(Request::Paste);
        return Outcome::Open;
    }
    match view.field {
        Field::Search => return search(state, view, key),
        Field::EditName | Field::EditLink | Field::Username | Field::Secret => {
            edit(clock, state, view, key);
        }
        _ => add(clock, state, view, key),
    }
    Outcome::Open
}

fn search(state: &State, view: &mut View, key: &Key) -> Outcome {
    let calendar = &state.calendar;
    match key.name.as_str() {
        "up" => view.step_chosen(-1),
        "down" => view.step_chosen(1),
        _ => match input::edit(&mut view.query, key) {
            Edit::Cancel if view.query.is_empty() => return Outcome::Close,
            Edit::Cancel => view.clear_search(calendar),
            Edit::Send => view.open_chosen(calendar),
            Edit::Changed => {
                view.query.retain(|char| char != '\n');
                view.typed(calendar);
            }
            Edit::Ignored => {}
        },
    }
    Outcome::Open
}

fn edit(clock: &Clock, state: &State, view: &mut View, key: &Key) {
    if key.name == "tab" {
        view.next_field(key.shift);
        return;
    }
    let Some(form) = &mut view.form else {
        return;
    };
    let edit = match view.field {
        Field::EditName => input::edit(&mut form.name, key),
        Field::EditLink => input::edit(&mut form.link, key),
        Field::Username => input::edit(&mut form.username, key),
        _ => input::edit(&mut form.secret, key),
    };
    match edit {
        Edit::Cancel => {
            view.stop_editing();
            clock.send(Request::StopEditing);
        }
        Edit::Send => {
            if form.ready(&state.calendar.editing) {
                clock.send(Request::Edit(form.changes()));
                view.retyped.clear();
            }
        }
        Edit::Changed => {
            form.tidy();
            view.retype();
        }
        Edit::Ignored => {}
    }
}

fn add(clock: &Clock, state: &State, view: &mut View, key: &Key) {
    if key.name == "tab" && view.field != Field::Country {
        view.field = match view.field {
            Field::Link => Field::Name,
            _ => Field::Link,
        };
        return;
    }
    let text = match view.field {
        Field::Link => &mut view.link,
        Field::Name => &mut view.name,
        _ => &mut view.country,
    };
    match input::edit(text, key) {
        Edit::Cancel => {
            let before = view.adding;
            view.close_add();
            clock.add_closed(before);
        }
        Edit::Send if view.field == Field::Country => {
            let holidays = &state.calendar.holidays;
            if let Some(known) = view.countries_found(holidays).first() {
                let color = holidays::fresh_color(holidays);
                holidays::add_country(clock, view, &known.code, color);
            }
        }
        Edit::Send => {
            if !view.link.trim().is_empty() && !state.calendar.adding.busy {
                clock.send(calendars::adding(
                    view,
                    view.new_color(&state.calendar.calendars),
                ));
                view.retyped.clear();
            }
        }
        Edit::Changed => {
            if view.field == Field::Link {
                view.link.retain(|char| char != '\n');
            }
            view.name = view.name.replace('\n', " ");
            view.country = view.country.replace('\n', " ");
            view.retype();
        }
        Edit::Ignored => {}
    }
}
