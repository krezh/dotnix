//! The Calendar tab: the month beside the picked day's events, and a Calendars view to manage
//! where they come from.

use std::{cell::Cell, collections::BTreeMap, rc::Rc, sync::Arc, time::Duration};

use chrono::{Days, NaiveDate};

use super::{
    agenda::{self, Listing},
    calendars, holidays, lines,
    list::{self, List},
    opened,
    parts::field,
    runtime::{Clock, Request},
    search::Found,
    state::{Calendar, Event, State},
    view::{Add, BODY_H, Field, Page, View, WIDTH, first_of},
    words,
};
use crate::{
    components::{calendar::Selection, card, item::TrailButton},
    features::PanelCx,
    panel::{
        Block, Button, CalendarView, DayMarks, EmptyAction, EmptyView, Grow, Header, InputView,
        Item, Lead, Mark, Pages, PanelView, Passing, Place, Placed, Split, TabLabel, Trail, Views,
    },
    theme::{CRITICAL, OVERLAY1},
    time,
    ui::{BLOCK_GAP, HEADING_SIZE, INSET},
};

pub const MONTH_W: f32 = 330.0;
/// The day's name over its events.
const HEADING_H: f32 = 30.0;
/// A line saying how the calendars stand, over the events.
pub const NOTE_H: f32 = 28.0;
const NOTE_GLYPH: f32 = 16.0;

/// How far the day's events move as they cross over.
const CROSS: f32 = 40.0;
pub const INNER_W: f32 = WIDTH - 2.0 * INSET;
pub const AGENDA_W: f32 = INNER_W - MONTH_W - card::GAP;

fn month(calendar: &Arc<Calendar>, view: &View, p: &PanelCx<'_>) -> Block {
    let mut month = CalendarView::new(
        view.offset,
        p.on_local::<Clock>(|_, view: &mut View| view.step(-1)),
        p.on_local::<Clock>(|_, view: &mut View| view.step(1)),
        {
            let calendar = calendar.clone();
            p.on_local::<Clock>(move |_, view: &mut View| view.back_to_today(&calendar))
        },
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
        let events = calendar.clone();
        month.on_pick = Some(p.on_local_with::<Clock, NaiveDate>(
            move |_, view: &mut View, day| {
                view.choose(day, &events);
            },
        ));
        month.marks = marks(calendar, view);
        month.tints = days_near(view)
            .filter_map(|day| Some((day, calendar.holidays.day_off(day)?)))
            .collect();
    }
    Block::Calendar(month)
}

/// Each day the months on show have, and those just around them.
fn days_near(view: &View) -> impl Iterator<Item = NaiveDate> {
    let below = view.motion.month.value().floor() as i32;
    let start = first_of(below.min(view.offset)).checked_sub_days(Days::new(7));
    let end = first_of(below.max(view.offset) + 2).checked_add_days(Days::new(14));
    start
        .zip(end)
        .into_iter()
        .flat_map(|(start, end)| start.iter_days().take_while(move |day| *day < end))
}

/// The days with something on them, or with something found, with the colors of what that is.
fn marks(calendar: &Calendar, view: &View) -> Vec<DayMarks> {
    let mut near = days_near(view);
    let Some(from) = near.next() else {
        return Vec::new();
    };
    let to = near.last().unwrap_or(from);
    // Every event is looked at once, not once a day: this runs for each frame that moves.
    let mut days: BTreeMap<NaiveDate, Vec<&Event>> = BTreeMap::new();
    for event in &calendar.events {
        let (first, last) = event.days();
        let last = last.min(to);
        for day in first.max(from).iter_days().take_while(|day| *day <= last) {
            days.entry(day).or_default().push(event);
        }
    }
    days.into_iter()
        .filter_map(|(day, mut events)| {
            // Those a day is left without shrink away in the colors they had.
            if let Some(found) = view.found.as_ref().filter(|_| !view.motion.fading(day)) {
                events.retain(|event| found.events.contains(&event.key));
            }
            if events.is_empty() {
                return None;
            }
            events.sort_by_key(|event| event.order());
            Some(DayMarks {
                day,
                colors: events
                    .into_iter()
                    .map(|event| calendar.color(event))
                    .collect(),
                grow: view.motion.grow(day),
            })
        })
        .collect()
}

/// For words that count minutes.
pub fn redraw_next_minute(now: i64, p: &PanelCx<'_>) {
    p.redraw_in(Duration::from_secs(60 - (now % 60).unsigned_abs()));
}

/// `blocks` moving as one, `shift` across, `drop` down, and this visible.
fn place(shift: f32, drop: f32, height: f32, opacity: f32) -> Place {
    Place {
        inset: 0.0,
        offset: shift,
        y: drop,
        height,
        opacity,
        drawn: None,
        covers: Default::default(),
        leaving: false,
    }
}

pub fn placed(width: f32, height: f32, blocks: Vec<(Place, Block)>) -> Block {
    Block::Placed(Placed {
        width,
        height,
        visible: None,
        still: height,
        rewind: None,
        aside: 0.0,
        spill: 0.0,
        list: None,
        blocks,
    })
}

fn views(calendar: &Arc<Calendar>, view: &View, p: &PanelCx<'_>) -> Views {
    let count = calendar.calendars.len();
    let events = calendar.clone();
    let search = InputView {
        glyph: p.glyph("calendar-search"),
        clear: p.glyph("calendar-clear").map(|glyph| {
            let clear = p.on_local::<Clock>(move |_, view: &mut View| view.clear_search(&events));
            (glyph, clear)
        }),
        away: view.page == Page::Calendars,
        ..field(&view.query, "Search events", Field::Search, view, p)
    };
    Views {
        lead: None,
        tabs: vec![
            TabLabel {
                label: "Events".into(),
                glyph: None,
                count: None,
                dot: None,
                done: false,
            },
            TabLabel {
                label: "Calendars".into(),
                glyph: None,
                count: (count > 0).then(|| count.to_string().into()),
                dot: None,
                done: false,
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
        field: Some(search),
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
        centered: false,
    }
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
pub fn empty(calendar: &Calendar, day: NaiveDate, height: f32, p: &PanelCx<'_>) -> Block {
    let (glyph, title, text, action) = if calendar.calendars.is_empty() && calendar.unread {
        (
            "calendar-error",
            calendars::UNREAD,
            calendars::UNREAD_WHY.to_owned(),
            None,
        )
    } else if calendar.calendars.is_empty() {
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
                        view.open_add(Add::Calendar);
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
        min_width: None,
        tint: None,
        glyph: p.glyph(glyph),
        title: title.into(),
        text: text.into(),
        action,
        height: Some(height),
    })
}

/// The day's name over its events, or how many are found. `turn` is which day crossed over to it
/// is, so its words change in place as a search starts and ends.
fn heading(calendar: &Calendar, day: NaiveDate, turn: u64, found: Option<&Found>) -> Block {
    let count = calendar.on(day).count();
    let detail = [
        words::near(day, View::today()).map(str::to_owned),
        (count > 0).then(|| words::events(count)),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    let (title, detail) = match found {
        Some(found) => ("Results".to_owned(), words::events(found.count())),
        None => (words::long_day(day), detail),
    };
    Block::Item(
        Item {
            id: format!("calendar-heading-{turn}").into(),
            title: title.into(),
            title_size: Some(HEADING_SIZE),
            detail: detail.into(),
            ..Default::default()
        },
        Vec::new(),
    )
}

/// What holiday the day is, if any, over its events, `room` tall in all.
fn day_list(state: &State, day: NaiveDate, room: f32, p: &PanelCx<'_>) -> Block {
    let Some(line) = holidays::line(&state.calendar.holidays, day, p) else {
        return events(state, day, room, p);
    };
    let left = (room - NOTE_H - BLOCK_GAP).max(NOTE_H);
    let line = placed(AGENDA_W, NOTE_H, vec![(place(0.0, 0.0, NOTE_H, 1.0), line)]);
    staggered(vec![line, events(state, day, left, p)])
}

/// The day's events, or what shows without any, `room` tall.
fn events(state: &State, day: NaiveDate, room: f32, p: &PanelCx<'_>) -> Block {
    let calendar = &state.calendar;
    let now = time::now();
    let today = View::today();
    let events: Vec<_> = calendar.on(day).collect();
    if events.is_empty() {
        return empty(calendar, day, room, p);
    }
    if day == today {
        redraw_next_minute(now, p);
    }
    let listing = Listing::new(Some(day), now);
    let rows = events
        .iter()
        .map(|event| {
            let key = event.key.clone();
            agenda::row(
                event,
                calendar,
                &listing,
                p.on_local::<Clock>(move |_, view: &mut View| view.open_event(&key)),
                None,
                p,
            )
        })
        .collect();
    Block::Scrolled(
        list::scroll(day).into(),
        room,
        vec![Block::Staggered {
            glides: true,
            blocks: rows,
        }],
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
    let motion = &view.motion;
    let dir = motion.agenda_dir;
    let listed = |list: Option<&List>, live: bool, day: NaiveDate| match list {
        Some(list) => lines::list(state, list, live, view, room, p),
        None => day_list(state, day, room, p),
    };
    let mut headings = vec![(
        place(0.0, dir * HEADING_H * (1.0 - at), HEADING_H, at),
        self::heading(calendar, day, motion.turn, view.found.as_ref()),
    )];
    let mut lists = vec![(
        place(dir * CROSS * (1.0 - at), 0.0, room, at),
        listed(motion.list.as_ref(), true, day),
    )];
    if let Some(from) = crossing {
        headings.push((
            place(0.0, -dir * HEADING_H * at, HEADING_H, 1.0 - at),
            self::heading(calendar, from, motion.turn.wrapping_sub(1), None),
        ));
        lists.push((
            Place {
                leaving: true,
                ..place(-dir * CROSS * at, 0.0, room, (1.0 - 1.6 * at).max(0.0))
            },
            listed(motion.passed.as_ref(), false, from),
        ));
    }
    let heading = placed(AGENDA_W, HEADING_H, headings);
    let list = placed(AGENDA_W, room, lists);
    let mut column = vec![heading];
    column.extend(notes);
    column.push(list);
    staggered(column)
}

fn staggered(blocks: Vec<Block>) -> Block {
    Block::Staggered {
        glides: false,
        blocks,
    }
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

/// The views the tab turns between, and the one it shows.
fn day_page(state: &State, view: &View, p: &PanelCx<'_>) -> (Views, Vec<Block>) {
    let across = view.motion.page.value().clamp(0.0, 1.0);
    let shown = usize::from(view.page == Page::Calendars);
    let events = if across < 1.0 || shown == 0 {
        vec![events_page(state, view, p)]
    } else {
        Vec::new()
    };
    let sources = if across > 0.0 || shown == 1 {
        calendars::blocks(&state.calendar, view, p)
    } else {
        Vec::new()
    };
    let pages = Block::Pages(Pages {
        width: INNER_W,
        shown,
        at: across,
        pages: vec![events, sources],
    });
    (views(&state.calendar, view, p), vec![pages])
}

/// The event opened, or on its way back into its row.
fn event_page(state: &State, view: &View, p: &PanelCx<'_>) -> Option<(Views, Vec<Block>)> {
    let calendar = &state.calendar;
    let key = view.event_shown()?;
    let event = calendar.events.iter().find(|event| event.key == *key)?;
    let now = time::now();
    if event.on(View::today()) {
        redraw_next_minute(now, p);
    }
    Some(opened::page(event, calendar, view.day(), now, p))
}

pub fn panel(state: &State, p: &PanelCx<'_>) -> Option<PanelView> {
    let view = p.local::<View>()?;
    let calendar = &state.calendar;
    if !calendar.enabled {
        return Some(PanelView {
            scroll: false,
            header: Header::Tabs,
            blocks: vec![month(calendar, view, p)],
        });
    }
    let back = view.opened.is_none();
    let (views, blocks) = match event_page(state, view, p) {
        Some(event) if view.motion.open.is_settled() && !back => event,
        Some(event) => {
            let day = day_page(state, view, p);
            let open = view.motion.open.value().clamp(0.0, 1.0);
            let key = view.event_shown()?;
            let (at, (mut coming, blocks), (leaving, left)) = if back {
                (1.0 - open, day, event)
            } else {
                (open, event, day)
            };
            // With no row on the day shown to grow out of, it is simply there.
            if view.lists(key, calendar) {
                coming.passing = Some(Passing {
                    blocks: left,
                    at,
                    rightwards: !back,
                    width: Rc::new(Cell::new(Some(INNER_W))),
                    grow: Some(Grow {
                        anchor: agenda::row_id(key).into(),
                        back,
                        tint: None,
                    }),
                    views: Some(Box::new(leaving)),
                });
            }
            (coming, blocks)
        }
        None => day_page(state, view, p),
    };
    let mut all = vec![Block::Views(views)];
    all.extend(blocks);
    Some(PanelView {
        scroll: view.page == Page::Calendars,
        header: Header::Tabs,
        blocks: all,
    })
}
