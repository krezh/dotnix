//! The Calendar tab: the month beside the picked day's events, and a Calendars view to manage
//! where they come from.

use chrono::{Days, NaiveDate};

use super::{
    agenda, calendars,
    runtime::{Clock, Request},
    state::{Calendar, State},
    view::{BODY_H, Page, View, WIDTH, first_of},
    words,
};
use crate::{
    components::{calendar::Selection, card, item::TrailButton},
    features::PanelCx,
    panel::{
        Block, Button, CalendarView, DayMarks, EmptyAction, EmptyView, Header, Item, Lead, Mark,
        PanelView, Place, Placed, Split, TabLabel, Trail, Views,
    },
    theme::{CRITICAL, OVERLAY1},
    time,
    ui::{BLOCK_GAP, HEADING_SIZE, INSET},
};

pub const MONTH_W: f32 = 330.0;
/// The day's name over its events.
const HEADING_H: f32 = 30.0;
/// A line saying how the calendars stand, over the events.
const NOTE_H: f32 = 28.0;
const NOTE_GLYPH: f32 = 16.0;

/// Between the two views as they slide past each other.
const PAGE_GAP: f32 = 24.0;
/// How far the day's events move as they cross over.
const CROSS: f32 = 40.0;
pub const INNER_W: f32 = WIDTH - 2.0 * INSET;
pub const AGENDA_W: f32 = INNER_W - MONTH_W - card::GAP;

fn month(calendar: &Calendar, view: &View, p: &PanelCx<'_>) -> Block {
    let mut month = CalendarView::new(
        view.offset,
        p.on_local::<Clock>(|_, view: &mut View| view.step(-1)),
        p.on_local::<Clock>(|_, view: &mut View| view.step(1)),
        p.on_local::<Clock>(|_, view: &mut View| view.back_to_today()),
    );
    month.week_start = calendar.week_start;
    month.position = view.motion.month.value();
    if calendar.enabled {
        month.picked = Some(view.day());
        month.selection = Some(Selection {
            column: view.motion.column.value(),
            row: view.motion.row.value(),
            opacity: view.motion.picked.value(),
        });
        month.on_pick =
            Some(p.on_local_with::<Clock, NaiveDate>(|_, view: &mut View, day| view.pick(day)));
        month.marks = marks(calendar, view);
    }
    Block::Calendar(month)
}

/// Each day the months on show have, with the colors of what falls on it.
fn marks(calendar: &Calendar, view: &View) -> Vec<DayMarks> {
    let below = view.motion.month.value().floor() as i32;
    let Some(start) = first_of(below.min(view.offset)).checked_sub_days(Days::new(7)) else {
        return Vec::new();
    };
    let Some(end) = first_of(below.max(view.offset) + 2).checked_add_days(Days::new(7)) else {
        return Vec::new();
    };
    start
        .iter_days()
        .take_while(|day| *day < end)
        .filter_map(|day| {
            let colors: Vec<u32> = calendar
                .on(day)
                .map(|event| calendar.color(event))
                .collect();
            (!colors.is_empty()).then(|| DayMarks {
                day,
                colors,
                grow: view.motion.grow(day),
            })
        })
        .collect()
}

/// `blocks` moving as one, `shift` across, `drop` down, and this visible.
fn place(shift: f32, drop: f32, height: f32, opacity: f32) -> Place {
    Place {
        inset: 0.0,
        offset: shift,
        y: drop,
        height,
        opacity,
        from_bottom: false,
        drawn: None,
    }
}

fn placed(width: f32, height: f32, blocks: Vec<(Place, Block)>) -> Block {
    Block::Placed(Placed {
        width,
        height,
        visible: None,
        still: height,
        rewind: None,
        blocks,
    })
}

fn views(calendar: &Calendar, view: &View, p: &PanelCx<'_>) -> Block {
    let count = calendar.calendars.len();
    Block::Views(Views {
        lead: None,
        tabs: vec![
            TabLabel {
                label: "Events".into(),
                glyph: None,
                count: None,
                dot: None,
            },
            TabLabel {
                label: "Calendars".into(),
                glyph: None,
                count: Some(count.to_string().into()),
                dot: None,
            },
        ],
        selected: usize::from(view.page == Page::Calendars),
        on_select: p.on_local_with::<Clock, usize>(|_, view: &mut View, tab| {
            view.show_page(if tab == 1 {
                Page::Calendars
            } else {
                Page::Events
            });
        }),
        picks: Vec::new(),
        segments: None,
        field: None,
        buttons: vec![Button {
            busy: calendar.first_sync > 0,
            ..Button::new(
                "Sync now",
                p.call::<Clock>(|clock| clock.send(Request::Sync)),
            )
            .glyph(p.glyph("calendar-sync"))
            .bare()
            .enabled(count > 0)
        }],
        icons: Vec::new(),
        passing: None,
        back: None,
        status: None,
    })
}

/// A line over the events saying how the calendars stand, if anything is wrong.
fn notes(calendar: &Calendar, now: i64, p: &PanelCx<'_>) -> Vec<Block> {
    let mut notes = Vec::new();
    if let Some(synced) = calendar.offline {
        let title = match synced {
            Some(synced) => format!("Offline · synced {}", crate::units::ago(now - synced)),
            None => "Offline".to_owned(),
        };
        notes.push(note("calendar-offline", title, OVERLAY1, None, p));
        return notes;
    }
    if calendar.first_sync > 0 && calendar.events.is_empty() {
        let title = format!(
            "Syncing {}…",
            crate::units::plural(calendar.first_sync, "calendar", "calendars")
        );
        notes.push(note("calendar-sync", title, OVERLAY1, None, p));
    }
    for source in &calendar.calendars {
        if let Some(error) = &source.error {
            // `cannot fetch: 403 Forbidden` names its calendar as `cannot fetch Work: 403 Forbidden`.
            let title = match error.split_once(": ") {
                Some((head, why)) if !head.contains('/') => {
                    format!("{head} {}: {why}", source.name)
                }
                _ => format!("{error} · {}", source.name),
            };
            let button = TrailButton {
                label: Some("Calendars".into()),
                glyph: None,
                turned: false,
                tint: Some(CRITICAL),
                on_click: p.on_local::<Clock>(|_, view: &mut View| {
                    view.show_page(Page::Calendars);
                }),
            };
            notes.push(note("calendar-error", title, CRITICAL, Some(button), p));
        }
    }
    notes
}

fn note(
    glyph: &str,
    title: String,
    color: u32,
    button: Option<TrailButton>,
    p: &PanelCx<'_>,
) -> Block {
    Block::Item(
        Item {
            id: format!("calendar-note-{title}").into(),
            lead: p.glyph(glyph).map(|path| Lead {
                mark: Some(Mark::Glyph(path, color)),
                size: Some(NOTE_GLYPH),
                ..Default::default()
            }),
            title: title.into(),
            title_color: Some(color),
            trail: button.map(Trail::Button).into_iter().collect(),
            ..Default::default()
        },
        Vec::new(),
    )
}

/// What the day's space shows with no events in it, centred down `height`.
fn empty(calendar: &Calendar, day: NaiveDate, height: f32, p: &PanelCx<'_>) -> Block {
    let (glyph, title, text, action) = if calendar.calendars.is_empty() {
        if calendar.allow_adding {
            (
                "calendar-none",
                "No calendars yet",
                "Add an ICS link from Proton Calendar, Google Calendar or any other calendar, and its events show here.".to_owned(),
                Some(EmptyAction {
                    label: "Add calendar".into(),
                    glyph: p.glyph("calendar-add"),
                    on_click: p.on_local::<Clock>(|_, view: &mut View| {
                        view.show_page(Page::Calendars);
                        view.field = super::view::Field::Link;
                    }),
                }),
            )
        } else {
            (
                "calendar-none",
                "No calendars yet",
                "Calendars come from your config, and it has none.".to_owned(),
                None,
            )
        }
    } else if calendar.first_sync > 0 && calendar.events.is_empty() {
        (
            "calendar-waiting",
            "Syncing…",
            "Events show as each calendar arrives.".to_owned(),
            None,
        )
    } else {
        (
            "calendar-free",
            "No events",
            format!("Nothing on {}.", words::long_day(day)),
            None,
        )
    };
    Block::Empty(EmptyView {
        tint: None,
        glyph: p.glyph(glyph),
        title: title.into(),
        text: text.into(),
        action,
        height: Some(height),
    })
}

/// The day's name over its events.
fn heading(calendar: &Calendar, day: NaiveDate) -> Block {
    let count = calendar.on(day).count();
    let detail = [
        words::near(day, View::today()).map(str::to_owned),
        (count > 0).then(|| words::events(count)),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    Block::Item(
        Item {
            id: format!("calendar-day-{day}").into(),
            title: words::long_day(day).into(),
            title_size: Some(HEADING_SIZE),
            detail: detail.into(),
            ..Default::default()
        },
        Vec::new(),
    )
}

/// The day's events, or what shows without any, `room` tall.
fn events(state: &State, view: &View, day: NaiveDate, room: f32, p: &PanelCx<'_>) -> Block {
    let calendar = &state.calendar;
    let now = time::now();
    let today = View::today();
    let events: Vec<_> = calendar.on(day).collect();
    if events.is_empty() {
        return empty(calendar, day, room, p);
    }
    if day == today {
        p.redraw_in(std::time::Duration::from_secs(
            60 - (now % 60).unsigned_abs(),
        ));
    }
    let rows = events
        .iter()
        .map(|event| {
            agenda::row(
                event,
                calendar,
                day,
                now,
                day == today,
                view.unfolding(&event.key),
                None,
                p,
            )
        })
        .collect();
    Block::Scrolled(
        format!("calendar-agenda-{day}").into(),
        room,
        vec![Block::Staggered(rows)],
    )
}

/// The picked day's events, the day before's crossing out as they cross in.
fn agenda(state: &State, view: &View, p: &PanelCx<'_>) -> Block {
    let calendar = &state.calendar;
    let day = view.day();
    let notes = notes(calendar, time::now(), p);
    let room = BODY_H - HEADING_H - BLOCK_GAP - notes.len() as f32 * (NOTE_H + BLOCK_GAP);
    let room = room.max(NOTE_H);
    // Laid out the same whether crossing or not, the day shown always first, so nothing is
    // taken for new and drawn in again as a crossing ends.
    let crossing = view.motion.agenda_from.filter(|from| *from != day);
    let at = if crossing.is_some() {
        view.motion.agenda.value().clamp(0.0, 1.0)
    } else {
        1.0
    };
    let dir = view.motion.agenda_dir;
    let mut headings = vec![(
        place(0.0, dir * HEADING_H * (1.0 - at), HEADING_H, at),
        self::heading(calendar, day),
    )];
    let mut lists = vec![(
        place(dir * CROSS * (1.0 - at), 0.0, room, at),
        events(state, view, day, room, p),
    )];
    if let Some(from) = crossing {
        headings.push((
            place(0.0, -dir * HEADING_H * at, HEADING_H, 1.0 - at),
            self::heading(calendar, from),
        ));
        lists.push((
            place(-dir * CROSS * at, 0.0, room, (1.0 - 1.6 * at).max(0.0)),
            events(state, view, from, room, p),
        ));
    }
    let heading = placed(AGENDA_W, HEADING_H, headings);
    let list = placed(AGENDA_W, room, lists);
    let mut column = vec![heading];
    column.extend(notes);
    column.push(list);
    Block::Staggered(column)
}

fn events_page(state: &State, view: &View, p: &PanelCx<'_>) -> Block {
    Block::Columns(
        Split::Lead {
            width: MONTH_W,
            height: BODY_H,
        },
        vec![month(&state.calendar, view, p), agenda(state, view, p)],
    )
}

fn calendars_page(state: &State, view: &View, p: &PanelCx<'_>) -> Block {
    Block::Scrolled(
        "calendar-sources".into(),
        BODY_H,
        calendars::blocks(&state.calendar, view, p),
    )
}

pub fn panel(state: &State, p: &PanelCx<'_>) -> Option<PanelView> {
    let view = p.local::<View>()?;
    let calendar = &state.calendar;
    let mut blocks = Vec::new();
    if !calendar.enabled {
        blocks.push(month(calendar, view, p));
        return Some(PanelView {
            scroll: false,
            header: Header::Tabs,
            blocks,
        });
    }
    blocks.push(views(calendar, view, p));
    let across = view.motion.page.value().clamp(0.0, 1.0);
    let travel = INNER_W + PAGE_GAP;
    // Each page keeps its own place whether the pages are sliding or not, the one out of view
    // left empty, so neither is taken for new and drawn in again as a slide ends.
    let events = if across < 1.0 {
        events_page(state, view, p)
    } else {
        Block::Staggered(Vec::new())
    };
    let sources = if across > 0.0 {
        calendars_page(state, view, p)
    } else {
        Block::Staggered(Vec::new())
    };
    blocks.push(placed(
        INNER_W,
        BODY_H,
        vec![
            (place(-travel * across, 0.0, BODY_H, 1.0), events),
            (place(travel * (1.0 - across), 0.0, BODY_H, 1.0), sources),
        ],
    ));
    Some(PanelView {
        scroll: false,
        header: Header::Tabs,
        blocks,
    })
}
