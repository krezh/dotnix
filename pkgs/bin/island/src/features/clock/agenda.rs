//! An event as a row: its hours and calendar over its title and place, led by its calendar's
//! color, saying when it is under way or how soon it starts; opened, what it says and what to do.

use chrono::NaiveDate;

use super::{
    runtime::Clock,
    state::{Calendar, Event},
    view::View,
    words,
};
use crate::{
    components::card::{Look, Motion},
    copy,
    features::PanelCx,
    launch,
    panel::{
        Block, ButtonRow, FrameView, Handler, IconButton, Item, Lead, Mark, Place, Placed, Text,
        Tone, Trail, on,
    },
    theme::{ACCENT, OVERLAY1},
    units,
};

pub const DETAILS_SIZE: f32 = crate::components::text::BODY_SIZE;
const DETAILS_LINE: f32 = crate::components::text::BODY_LINE;
/// A description shows at most this many lines.
pub const DETAILS_LINES: usize = 6;
/// What the details have to wrap in: the day's column, less the frame's padding, the lead and
/// the gap after it.
pub const DETAILS_W: f32 = super::panel::AGENDA_W - 2.0 * 8.0 - 40.0 - 12.0;
/// Over the details, and between their text and buttons.
const DETAILS_GAP: f32 = 8.0;
const BUTTONS_H: f32 = crate::ui::CONTROL_H;

/// How tall the details are with this many lines of description, and buttons or not.
pub fn details_height(lines: usize, buttons: bool) -> f32 {
    let text = lines as f32 * DETAILS_LINE;
    let buttons = if buttons { BUTTONS_H } else { 0.0 };
    let between = if text > 0.0 && buttons > 0.0 {
        DETAILS_GAP
    } else {
        0.0
    };
    if text + buttons > 0.0 {
        DETAILS_GAP + text + between + buttons + 2.0
    } else {
        0.0
    }
}

fn maps_url(location: &str) -> String {
    let mut query = String::with_capacity(location.len());
    for byte in location.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                query.push(byte as char);
            }
            _ => {
                use std::fmt::Write;
                let _ = write!(query, "%{byte:02X}");
            }
        }
    }
    format!("https://www.openstreetmap.org/search?query={query}")
}

fn overline(event: &Event, calendar: &Calendar, day: NaiveDate) -> String {
    let name = calendar.name(event);
    words::day_progress(event, day)
        .into_iter()
        .chain([words::hours(event)])
        .chain((!name.is_empty()).then(|| name.to_owned()))
        .chain(event.tentative.then(|| "Tentative".to_owned()))
        .chain(event.free.then(|| "Free".to_owned()))
        .collect::<Vec<_>>()
        .join(" · ")
}
fn place(y: f32, height: f32, opacity: f32, drawn: Option<f32>) -> Place {
    Place {
        inset: 0.0,
        offset: 0.0,
        y,
        height,
        opacity,
        from_bottom: false,
        drawn,
    }
}

/// What an opened event says and what to do with it, `open` of the way unfolded from the top,
/// `full` tall once open.
fn details(event: &Event, open: f32, full: f32, p: &PanelCx<'_>) -> Option<Block> {
    let mut held = Vec::new();
    let has_buttons = event.link.is_some() || event.location.is_some();
    if let Some(description) = &event.description {
        let mut text = Text::new(Tone::Body, description.clone());
        text.lines = Some(DETAILS_LINES);
        let below = if has_buttons {
            DETAILS_GAP + BUTTONS_H
        } else {
            0.0
        };
        let height = (full - DETAILS_GAP - 2.0 - below).max(DETAILS_LINE);
        held.push((DETAILS_GAP, height, Block::Text(text)));
    }
    let mut buttons = Vec::new();
    if let Some(link) = event.link.clone() {
        buttons.push(IconButton {
            glyph: p.glyph("calendar-join"),
            ..IconButton::text(
                "Join",
                false,
                on(move |_| launch::open(&link, "the event's link")),
            )
        });
    }
    if let Some(location) = event.location.clone() {
        let maps = maps_url(&location);
        buttons.push(IconButton {
            glyph: p.glyph("calendar-copy"),
            ..IconButton::text(
                "Copy location",
                false,
                on(move |_| copy::text(location.clone())),
            )
        });
        buttons.push(IconButton {
            glyph: p.glyph("calendar-maps"),
            ..IconButton::text(
                "Maps",
                false,
                on(move |_| launch::open(&maps, "the event's location")),
            )
        });
    }
    if !buttons.is_empty() {
        held.push((
            full - BUTTONS_H - 2.0,
            BUTTONS_H,
            Block::Buttons(ButtonRow {
                lead: None,
                buttons,
                compact: true,
                indent: 0.0,
                menu: None,
                end: false,
                fill: false,
                labels: true,
            }),
        ));
    }
    if held.is_empty() || full <= 0.0 {
        return None;
    }
    let open = open.clamp(0.0, 1.0);
    let shown = full * open;
    // The place shows the bottom of what it draws, so what it holds is lifted to keep its top in view.
    let lift = full - shown;
    let inner = Block::Placed(Placed {
        width: DETAILS_W,
        height: full,
        visible: None,
        still: full,
        rewind: None,
        blocks: held
            .into_iter()
            .map(|(top, height, block)| (place(top + lift, height, 1.0, None), block))
            .collect(),
    });
    Some(Block::Placed(Placed {
        width: DETAILS_W,
        height: shown,
        visible: None,
        still: shown,
        rewind: None,
        blocks: vec![(place(0.0, shown, open, Some(full)), inner)],
    }))
}

/// How it stands at `now`: under way, later today, or neither.
fn trail(event: &Event, now: i64, today: bool) -> Option<Trail> {
    if event.all_day() || !today {
        return None;
    }
    let (starts, ends) = (event.starts(), event.ends());
    if starts <= now && now < ends {
        let left = units::span(u64::try_from(ends - now).unwrap_or(0));
        Some(Trail::Status(format!("Now · {left} left").into(), ACCENT))
    } else if starts > now {
        Some(Trail::Faint(words::until(starts, now).into()))
    } else {
        None
    }
}

pub fn row(
    event: &Event,
    calendar: &Calendar,
    day: NaiveDate,
    now: i64,
    today: bool,
    unfolding: Option<(f32, f32)>,
    click: Option<Handler>,
    p: &PanelCx<'_>,
) -> Block {
    let tint = calendar.color(event);
    let past = event.ends() <= now;
    let muted = past || event.tentative;
    let glyph = if event.all_day() {
        "calendar-day"
    } else {
        "calendar-event"
    };
    let item = Item {
        id: format!("calendar-event-{}", event.key).into(),
        lead: Some(Lead {
            mark: p.glyph(glyph).map(|path| Mark::Glyph(path, tint)),
            tint: Some(tint),
            faded: muted,
            ..Default::default()
        }),
        overline: Some(overline(event, calendar, day).into()),
        title: event.title.clone().into(),
        title_color: muted.then_some(OVERLAY1),
        detail: event.location.clone().unwrap_or_default().into(),
        trail: trail(event, now, today).into_iter().collect(),
        ..Default::default()
    };
    let under: Vec<Block> = unfolding
        .filter(|(open, _)| *open > 0.001)
        .and_then(|(open, full)| details(event, open, full, p))
        .into_iter()
        .collect();
    let key = event.key.clone();
    let description = event.description.clone();
    let buttons = event.link.is_some() || event.location.is_some();
    let opens = description.is_some() || buttons;
    Block::Frame(
        FrameView {
            id: format!("calendar-frame-{}", event.key).into(),
            look: Look::Inset,
            on_click: click.or_else(|| {
                opens.then(|| {
                    p.on_local::<Clock>(move |_, view: &mut View| {
                        view.toggle(&key, description.clone(), buttons);
                    })
                })
            }),
            on_dismiss: None,
            countdown: None,
            selected: false,
            motion: Motion::Still,
            shown_height: None,
            min_height: None,
        },
        vec![Block::Item(item, under)],
    )
}

#[cfg(test)]
#[path = "agenda_test.rs"]
mod tests;
