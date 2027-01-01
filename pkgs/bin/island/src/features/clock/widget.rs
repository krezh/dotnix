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
    theme::{PEACH, SUBTEXT0},
    tooltip::{Row, Tooltip},
    units,
};

const GAP: f32 = 6.0;
const DOT: f32 = 8.0;

/// Today's whole-day events, and apart from them the event under way and the next.
fn agenda(calendar: &Calendar, now: i64) -> (Vec<Row>, Vec<Row>) {
    if !calendar.enabled || !calendar.next_event_tip {
        return (Vec::new(), Vec::new());
    }
    let today = View::today();
    let days = calendar
        .on(today)
        .filter(|event| event.all_day() && !event.declined())
        .map(|event| {
            Row::new("All day", calendar.color(event), event.title.as_str())
                .detail(traits(event).join(" · "))
        })
        .collect();
    let (current, next) = calendar.current_and_next(now);
    let current = current.map(|event| {
        let left = units::span(u64::try_from(event.ends() - now).unwrap_or(0));
        row(calendar, event, None).pill(format!("{left} left"), calendar.color(event))
    });
    let next = next.map(|event| {
        let (day, _) = event.days();
        let day = (day != today).then(|| words::day(day, today));
        row(calendar, event, day).quiet(words::until(event.starts(), now))
    });
    (days, current.into_iter().chain(next).collect())
}

/// What sets an event apart, in a word each.
fn traits(event: &Event) -> Vec<&'static str> {
    standing(event)
        .chain(event.repeats().then_some("Repeats"))
        .collect()
}

/// Its start and title, over `Thursday 3 December · Until 10:00 · Room 3`.
fn row(calendar: &Calendar, event: &Event, day: Option<String>) -> Row {
    let place = facts::place(event).map(|(name, _)| name);
    let detail = day
        .into_iter()
        .chain([words::ending(event)])
        .chain(place)
        .chain(traits(event).into_iter().map(str::to_owned))
        .collect::<Vec<_>>()
        .join(" · ");
    Row::new(
        words::clock(event.starts()),
        calendar.color(event),
        event.title.as_str(),
    )
    .detail(detail)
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
    let (days, events) = agenda(&state.calendar, now.timestamp());
    let tooltip = Tooltip::named(now.format("%A, %-d %B %Y").to_string())
        .glyph(w.glyph("tab-calendar"), PEACH)
        .rows(days)
        .apart(events);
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
