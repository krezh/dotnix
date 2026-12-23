//! The list beside the month, drawn line by line as each stands or glides.

use std::collections::HashMap;

use super::{
    agenda::{self, Listing},
    holidays,
    list::{Line, List, Row},
    panel::{AGENDA_W, empty, redraw_next_minute},
    runtime::Clock,
    state::{Event, State},
    view::View,
};
use crate::{
    features::PanelCx,
    panel::{Block, EmptyView, Glass, Listed, Place, Placed},
    theme::SUBTEXT0,
    time,
};

/// How far a line rises as it comes in.
const RISE: f32 = 8.0;

/// `None` for an event no longer there.
fn line(
    row: &Row,
    height: f32,
    events: &HashMap<&str, &Event>,
    state: &State,
    p: &PanelCx<'_>,
) -> Option<Block> {
    let calendar = &state.calendar;
    match &row.line {
        Line::Caption(words) => Some(Block::caption(*words, SUBTEXT0)),
        Line::Event(key) => {
            let event = *events.get(key.as_str())?;
            let day = row.day.unwrap_or_else(|| event.days().0);
            let (opened, pointed) = (key.clone(), key.clone());
            Some(agenda::row(
                event,
                calendar,
                &Listing::new(row.day, time::now()),
                p.on_local::<Clock>(move |_, view: &mut View| view.open_event_on(day, &opened)),
                Some(p.on_local::<Clock>(move |_, view: &mut View| view.point(&pointed))),
                p,
            ))
        }
        Line::Holiday(day) => holidays::line(&calendar.holidays, *day, p),
        Line::NoEvents(day) => Some(empty(calendar, *day, height, p)),
        Line::NothingFound => Some(Block::Empty(EmptyView {
            min_width: None,
            tint: None,
            glyph: None,
            title: "Nothing found".into(),
            text: "".into(),
            action: None,
            height: Some(height),
        })),
    }
}

/// The list, `room` of it showing and the rest scrolling. `live` is the one the keys move along,
/// rather than one on its way out.
pub fn list(
    state: &State,
    list: &List,
    live: bool,
    view: &View,
    room: f32,
    p: &PanelCx<'_>,
) -> Block {
    redraw_next_minute(time::now(), p);
    let events: HashMap<&str, &Event> = state
        .calendar
        .events
        .iter()
        .map(|event| (event.key.as_str(), event))
        .collect();
    let blocks = list
        .rows
        .iter()
        .filter_map(|row| {
            let height = row
                .height
                .unwrap_or_else(|| (room - row.y.target()).max(0.0));
            let shown = row.shown.value();
            let rise = if row.leaving {
                0.0
            } else {
                RISE * (1.0 - shown)
            };
            let place = Place {
                inset: 0.0,
                offset: 0.0,
                y: row.y.value() + rise,
                height,
                opacity: shown,
                from_bottom: false,
                drawn: None,
                cut: (0.0, 0.0),
                leaving: row.leaving,
            };
            Some((place, line(row, height, &events, state, p)?))
        })
        .collect();
    let height = list.height().max(room);
    let glass = &view.motion.glass;
    Block::Placed(Placed {
        width: AGENDA_W,
        height,
        visible: Some(room),
        still: height,
        rewind: None,
        aside: 0.0,
        spill: 0.0,
        list: Some(Listed {
            scroll: list.scroll.clone().into(),
            glass: live.then(|| Glass {
                y: glass.y.value(),
                height: super::list::ROW_H,
                opacity: glass.shown.value(),
            }),
            seek: view
                .motion
                .seek
                .as_ref()
                .filter(|_| live)
                .map(|seek| seek.now()),
        }),
        blocks,
    })
}
