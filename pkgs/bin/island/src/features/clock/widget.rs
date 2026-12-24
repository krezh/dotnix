//! The clock in the bar, its tooltip an agenda under the date: today's whole-day events, the event
//! under way and the next, each with when and where it is. An event about to start or under way is
//! counted down beside the date.

use chrono::{DateTime, Local};

use super::{
    agenda::standing,
    facts,
    runtime::Clock,
    soon::{self, Soon},
    state::{Calendar, Event, State},
    view::View,
    words,
};
use crate::{
    bar_widget::{BarWidget, Emphasis, Frame, Part},
    features::{Surface, WidgetCx},
    stage::Panel,
    theme::SUBTEXT0,
    tooltip::{AgendaRow, Tooltip},
    units,
};

const GAP: f32 = 6.0;
const DOT: f32 = 8.0;

/// Today's whole-day events, then the event under way and the next, as the tooltip's agenda.
pub fn agenda(calendar: &Calendar, now: i64) -> Vec<AgendaRow> {
    if !calendar.enabled || !calendar.next_event_tip {
        return Vec::new();
    }
    let today = View::today();
    let mut rows: Vec<AgendaRow> = calendar
        .on(today)
        .filter(|event| event.all_day() && !event.declined())
        .map(|event| AgendaRow {
            time: "All day".into(),
            color: calendar.color(event),
            title: event.title.as_str().into(),
            tag: None,
            detail: Some(traits(event).join(" · "))
                .filter(|detail| !detail.is_empty())
                .map(Into::into),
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

/// What sets an event apart, in a word each.
fn traits(event: &Event) -> Vec<&'static str> {
    standing(event)
        .chain(event.repeats().then_some("Repeats"))
        .collect()
}

/// Its start, title and tag, over `Thursday 3 December · 09:30 – 10:00 · Room 3 · in 2d 1h`.
fn row(
    calendar: &Calendar,
    event: &Event,
    tag: Option<&str>,
    day: Option<String>,
    soon: String,
) -> AgendaRow {
    let place = facts::place(event).map(|(name, _)| name);
    let detail = day
        .into_iter()
        .chain([words::hours(event)])
        .chain(place)
        .chain(traits(event).into_iter().map(str::to_owned))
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

/// What the clock counts down to, fading in as the bar widens for it, and out as it narrows.
fn soon(state: &State, w: &WidgetCx<'_>) -> Option<Part> {
    let now = soon::at(&state.calendar, state.minute * 60);
    let motion = w.local::<View>().map(|view| &view.motion);
    let shown = motion.map_or(1.0, |motion| motion.soon.value());
    let room = motion.map_or(1.0, |motion| motion.soon_room.value());
    let Soon { color, words } = now.or_else(|| {
        let motion = motion.filter(|motion| !motion.soon_room.is_settled())?;
        motion.said.clone()
    })?;
    let widget = BarWidget::new(Frame::Row)
        .gap(GAP)
        .opacity(shown.clamp(0.0, 1.0))
        .share(room.clamp(0.0, 1.0))
        .part(Part::Pill {
            width: DOT,
            height: DOT,
            color,
        })
        .part(Part::Cluster {
            color: SUBTEXT0,
            parts: vec![Part::text(words, Emphasis::Small)],
        });
    Some(Part::Widget(widget))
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
    let calendar = &state.calendar;
    let soon = soon(state, w);
    let date = Part::text(now.format("%a %-d").to_string(), Emphasis::Small);
    let date = match calendar.holidays.date_tint(now.date_naive()) {
        Some(color) if calendar.enabled => Part::Cluster {
            color,
            parts: vec![date],
        },
        _ => date,
    };
    Some(
        w.base()
            .gap(GAP)
            .tooltip(tooltip)
            .part(Part::text(now.format("%H:%M").to_string(), Emphasis::Title))
            .part(date)
            .parts(soon)
            .on_click(w.toggle(Clock::panel_handle()))
            .on_right(w.toggle(Panel::Dashboard)),
    )
}

#[cfg(test)]
#[path = "widget_test.rs"]
mod tests;
