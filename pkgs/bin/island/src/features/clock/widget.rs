//! The clock in the bar, its tooltip an agenda under the date: today's whole-day events, the event
//! under way and the next, each with when and where it is.

use chrono::{DateTime, Local};

use super::{
    runtime::Clock,
    state::{Calendar, Event, State},
    view::View,
    words,
};
use crate::{
    bar_widget::{BarWidget, Emphasis, Part},
    features::{Surface, WidgetCx},
    stage::Panel,
    tooltip::{AgendaRow, Tooltip},
    units,
};

const GAP: f32 = 6.0;

/// Today's whole-day events, then the event under way and the next, as the tooltip's agenda.
pub fn agenda(calendar: &Calendar, now: i64) -> Vec<AgendaRow> {
    if !calendar.enabled || !calendar.next_event_tip {
        return Vec::new();
    }
    let today = View::today();
    let mut rows: Vec<AgendaRow> = calendar
        .on(today)
        .filter(|event| event.all_day())
        .map(|event| AgendaRow {
            time: "All day".into(),
            color: calendar.color(event),
            title: event.title.as_str().into(),
            tag: None,
            detail: None,
        })
        .collect();
    let (current, next) = calendar.current_and_next(now);
    if let Some(event) = current {
        let left = units::span(u64::try_from(event.ends() - now).unwrap_or(0));
        rows.push(row(
            calendar,
            event,
            Some("now"),
            None,
            format!("{left} left"),
        ));
    }
    if let Some(event) = next {
        let (day, _) = event.days();
        let day = (day != today).then(|| words::day(day, today));
        rows.push(row(
            calendar,
            event,
            None,
            day,
            words::until(event.starts(), now),
        ));
    }
    rows
}

/// Its start, title and tag, over `Thursday 3 December · 09:30 – 10:00 · Room 3 · in 2d 1h`.
fn row(
    calendar: &Calendar,
    event: &Event,
    tag: Option<&str>,
    day: Option<String>,
    soon: String,
) -> AgendaRow {
    let place = event
        .location
        .as_deref()
        .and_then(|place| place.lines().map(str::trim).find(|line| !line.is_empty()))
        .map(str::to_owned);
    let detail = day
        .into_iter()
        .chain([words::hours(event)])
        .chain(place)
        .chain([soon])
        .collect::<Vec<_>>()
        .join(" · ");
    AgendaRow {
        time: words::clock(event.starts()).into(),
        color: calendar.color(event),
        title: event.title.as_str().into(),
        tag: tag.map(Into::into),
        detail: Some(detail.into()),
    }
}

pub fn widget(state: &State, w: &mut WidgetCx<'_>) -> Option<BarWidget> {
    let now = DateTime::from_timestamp(state.minute * 60, 0)?.with_timezone(&Local);
    let heading = now.format("%A, %-d %B %Y").to_string();
    let rows = agenda(&state.calendar, now.timestamp());
    let tooltip = if rows.is_empty() {
        Tooltip::text(heading)
    } else {
        Tooltip::Agenda {
            heading: heading.into(),
            rows,
        }
    };
    Some(
        w.base()
            .gap(GAP)
            .tooltip(tooltip)
            .part(Part::text(now.format("%H:%M").to_string(), Emphasis::Title))
            .part(Part::text(
                now.format("%a %-d").to_string(),
                Emphasis::Small,
            ))
            .on_click(w.toggle(Clock::panel_handle()))
            .on_right(w.toggle(Panel::Dashboard)),
    )
}

#[cfg(test)]
#[path = "widget_test.rs"]
mod tests;
