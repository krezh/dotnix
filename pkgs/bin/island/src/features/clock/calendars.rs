//! The Calendars view: each calendar with its color, whether it shows and how its last fetch
//! went; a field to add one by its link; and the reminder. What the config sets carries a Config
//! chip and cannot be changed here.

use super::{
    panel::INNER_W,
    runtime::{Clock, Request},
    state::{Calendar, Source},
    view::{Field as Typing, Open, View},
};
use crate::{
    components::card::{Look, Motion},
    features::PanelCx,
    palette,
    panel::{
        Block, Choice, Dropdown, Field, FrameView, InputView, Item, Lead, Mark, Place, Placed,
        Tint, Trail,
    },
    theme::{CRITICAL, OVERLAY1, SUBTEXT0, TEAL, YELLOW},
    time, units,
};

const NAME_W: f32 = 180.0;
/// Each calendar's row, so rows can fold away and others close up after them.
const ROW_H: f32 = 56.0;
const ROW_GAP: f32 = 8.0;
/// How far a calendar added rises as it fades in.
const RISE: f32 = 10.0;
const REMINDERS: [Option<u32>; 5] = [None, Some(5), Some(10), Some(15), Some(30)];

fn reminder_label(minutes: Option<u32>) -> String {
    match minutes {
        None => "Off".to_owned(),
        Some(minutes) => format!("{}m before", minutes),
    }
}

fn frame(id: String) -> FrameView {
    FrameView {
        id: id.into(),
        look: Look::Inset,
        on_click: None,
        on_dismiss: None,
        countdown: None,
        selected: false,
        motion: Motion::Still,
        shown_height: None,
        min_height: None,
    }
}

fn config_chip() -> Tint {
    Tint::Chip("Config".into(), TEAL)
}

fn colors(
    id: String,
    current: &'static str,
    open: bool,
    p: &PanelCx<'_>,
    toggle: Open,
    pick: impl Fn(&Clock, &mut View, &'static str) + 'static,
) -> Dropdown {
    Dropdown {
        id: id.into(),
        choices: palette::NAMES
            .iter()
            .map(|name| Choice {
                label: units::capitalise(name).into(),
                glyph: None,
                detail: None,
                swatch: palette::color(name),
            })
            .collect(),
        selected: palette::NAMES.iter().position(|name| *name == current),
        open,
        on_toggle: p.on_local::<Clock>(move |_, view: &mut View| {
            view.open = (view.open.as_ref() != Some(&toggle)).then(|| toggle.clone());
        }),
        on_select: p.on_local_with::<Clock, usize>(move |clock, view: &mut View, index| {
            view.open = None;
            if let Some(name) = palette::NAMES.get(index) {
                pick(clock, view, name);
            }
        }),
        height: None,
    }
}

/// Where it comes from and how its last fetch went.
fn line(source: &Source, offline: bool) -> Block {
    let now = time::now();
    if let Some(error) = &source.error
        && !offline
    {
        let synced = source
            .synced
            .map(|synced| format!(" · synced {}", units::ago(now - synced)))
            .unwrap_or_default();
        return Block::caption(format!("{error}{synced}"), CRITICAL);
    }
    let mut parts = Vec::new();
    if !source.host.is_empty() {
        parts.push(source.host.clone());
    }
    parts.push(match source.synced {
        Some(synced) => format!("synced {}", units::ago(now - synced)),
        None => "Syncing…".to_owned(),
    });
    if source.synced.is_some() {
        parts.push(units::plural(source.events, "event", "events"));
    }
    Block::caption(parts.join(" · "), OVERLAY1)
}

fn source(source: &Source, calendar: &Calendar, view: &View, p: &PanelCx<'_>) -> Block {
    let tint = palette::color(source.color.value).unwrap_or(OVERLAY1);
    let id = format!("calendar-source-{}", source.key);
    let mut trail = Vec::new();
    if source.color.fixed {
        trail.push(Trail::Status(
            units::capitalise(source.color.value).into(),
            tint,
        ));
    } else {
        let key = source.key.clone();
        let open = view.open == Some(Open::Color(source.key.clone()));
        trail.push(Trail::Dropdown(colors(
            format!("calendar-color-{}", source.key),
            source.color.value,
            open,
            p,
            Open::Color(source.key.clone()),
            move |clock, _, name| clock.send(Request::Color(key.clone(), name)),
        )));
    }
    let shown = source.shown.value;
    let key = source.key.clone();
    trail.push(Trail::Tick(
        shown,
        (!source.shown.fixed)
            .then(|| p.call::<Clock>(move |clock| clock.send(Request::Shown(key.clone(), !shown)))),
    ));
    if !source.config {
        let key = source.key.clone();
        let index = calendar
            .calendars
            .iter()
            .position(|each| each.key == source.key)
            .unwrap_or(0);
        let gone = source.clone();
        trail.push(Trail::Close {
            group: id.clone().into(),
            on_click: p.on_local::<Clock>(move |clock, view: &mut View| {
                view.motion.remove(index, gone.clone());
                clock.send(Request::Remove(key.clone()));
            }),
        });
    }
    let item = Item {
        id: format!("{id}-item").into(),
        lead: Some(Lead {
            mark: p.glyph("tab-calendar").map(|path| Mark::Glyph(path, tint)),
            tint: Some(tint),
            faded: !shown,
            ..Default::default()
        }),
        title: source.name.clone().into(),
        tinted: if source.config {
            vec![config_chip()]
        } else {
            Vec::new()
        },
        trail,
        trail_beside: true,
        ..Default::default()
    };
    Block::Frame(
        FrameView {
            min_height: Some(ROW_H),
            ..frame(id)
        },
        vec![Block::Item(
            item,
            vec![line(source, calendar.offline.is_some())],
        )],
    )
}

/// Every calendar, one rising in where it was added and one folding away where it was removed.
fn sources(calendar: &Calendar, view: &View, p: &PanelCx<'_>) -> Block {
    let leaving = &view.motion.leaving;
    let mut rows: Vec<(f32, f32, f32, Block)> = calendar
        .calendars
        .iter()
        .filter(|each| !leaving.iter().any(|gone| gone.source.key == each.key))
        .map(|each| {
            let rise = view.motion.rise(&each.key);
            (
                1.0,
                rise,
                RISE * (1.0 - rise),
                source(each, calendar, view, p),
            )
        })
        .collect();
    for gone in leaving {
        let fold = gone.fold.value().clamp(0.0, 1.0);
        let at = gone.index.min(rows.len());
        rows.insert(
            at,
            (fold, fold, 0.0, source(&gone.source, calendar, view, p)),
        );
    }
    let mut y = 0.0;
    let mut blocks = Vec::new();
    for (share, opacity, drop, block) in rows {
        let height = ROW_H * share;
        blocks.push((
            Place {
                inset: 0.0,
                offset: 0.0,
                y: y + drop,
                height,
                opacity,
                from_bottom: false,
                drawn: Some(ROW_H),
            },
            block,
        ));
        y += height + ROW_GAP * share;
    }
    let height = (y - ROW_GAP).max(0.0);
    Block::Placed(Placed {
        width: INNER_W,
        height,
        visible: None,
        still: height,
        rewind: None,
        blocks,
    })
}

fn add(calendar: &Calendar, view: &View, p: &PanelCx<'_>) -> Vec<Block> {
    let busy = calendar.adding.busy;
    let ready = !view.link.trim().is_empty() && !busy;
    let link = InputView {
        text: view.link.clone().into(),
        placeholder: "Paste an ICS link: https://… or webcal://…".into(),
        max_lines: 1,
        send_glyph: p.glyph("calendar-add"),
        on_send: ready.then(|| submit(view, calendar, p)),
        busy,
        on_stop: None,
        secret: false,
        focused: view.field == Typing::Link,
        on_focus: Some(p.on_local::<Clock>(|_, view: &mut View| view.field = Typing::Link)),
    };
    let color = view.new_color(calendar.calendars.len());
    let name = Item {
        id: "calendar-add-name".into(),
        title: "Name".into(),
        trail: vec![
            Trail::Field(Field {
                text: view.name.clone().into(),
                placeholder: "From the calendar".into(),
                width: NAME_W,
                focused: view.field == Typing::Name,
                on_focus: Some(p.on_local::<Clock>(|_, view: &mut View| view.field = Typing::Name)),
                folded: None,
            }),
            Trail::Dropdown(colors(
                "calendar-color-new".to_owned(),
                color,
                view.open == Some(Open::NewColor),
                p,
                Open::NewColor,
                |_, view, name| view.color = Some(name),
            )),
        ],
        ..Default::default()
    };
    let mut held = vec![Block::Input(link), Block::Item(name, Vec::new())];
    if let Some(error) = &calendar.adding.error {
        held.push(Block::caption(error.clone(), CRITICAL));
    }
    held.push(Block::caption(
        if busy {
            "Checking the link…"
        } else {
            "Links added here are kept in island's encrypted database. Calendars marked Config come from your config."
        },
        OVERLAY1,
    ));
    vec![
        Block::heading("Add calendar"),
        Block::Frame(frame("calendar-add".to_owned()), held),
    ]
}

/// Sends what is typed, to be checked and kept.
pub fn submit(view: &View, calendar: &Calendar, p: &PanelCx<'_>) -> crate::panel::Handler {
    let link = view.link.clone();
    let name = view.name.clone();
    let color = view.new_color(calendar.calendars.len());
    p.call::<Clock>(move |clock| {
        clock.send(Request::Add {
            link: link.clone(),
            name: name.clone(),
            color,
        });
    })
}

fn reminder(calendar: &Calendar, view: &View, p: &PanelCx<'_>) -> Vec<Block> {
    let setting = calendar.reminder;
    let trail = if setting.fixed {
        Trail::Text(reminder_label(setting.value).into(), SUBTEXT0)
    } else {
        Trail::Dropdown(Dropdown {
            id: "calendar-reminder".into(),
            choices: REMINDERS
                .iter()
                .map(|minutes| Choice {
                    label: reminder_label(*minutes).into(),
                    glyph: None,
                    detail: None,
                    swatch: None,
                })
                .collect(),
            selected: REMINDERS
                .iter()
                .position(|minutes| *minutes == setting.value),
            open: view.open == Some(Open::Reminder),
            on_toggle: p.on_local::<Clock>(|_, view: &mut View| {
                view.open = (view.open != Some(Open::Reminder)).then_some(Open::Reminder);
            }),
            on_select: p.on_local_with::<Clock, usize>(|clock, view: &mut View, index| {
                view.open = None;
                if let Some(minutes) = REMINDERS.get(index) {
                    clock.send(Request::Reminder(*minutes));
                }
            }),
            height: None,
        })
    };
    let item = Item {
        id: "calendar-reminder-item".into(),
        lead: p.glyph("calendar-remind").map(|path| Lead {
            mark: Some(Mark::Glyph(path, YELLOW)),
            tint: Some(YELLOW),
            ..Default::default()
        }),
        title: "Remind me".into(),
        tinted: if setting.fixed {
            vec![config_chip()]
        } else {
            Vec::new()
        },
        trail: vec![trail],
        trail_beside: true,
        ..Default::default()
    };
    vec![
        Block::heading("Reminders"),
        Block::Frame(
            frame("calendar-reminder".to_owned()),
            vec![Block::Item(
                item,
                vec![Block::caption(
                    "An event's own alarm is used when it has one",
                    OVERLAY1,
                )],
            )],
        ),
    ]
}

pub fn blocks(calendar: &Calendar, view: &View, p: &PanelCx<'_>) -> Vec<Block> {
    let mut blocks = Vec::new();
    if !calendar.calendars.is_empty() || !view.motion.leaving.is_empty() {
        blocks.push(sources(calendar, view, p));
    }
    if calendar.calendars.is_empty() && view.motion.leaving.is_empty() {
        blocks.push(Block::empty(
            p.glyph("calendar-none"),
            "No calendars yet",
            if calendar.allow_adding {
                "Add one below."
            } else {
                "Your config has none."
            },
        ));
    }
    if calendar.allow_adding {
        blocks.extend(add(calendar, view, p));
    } else {
        blocks.push(Block::caption(
            "Calendars come from your config. Adding them here is turned off there.",
            OVERLAY1,
        ));
    }
    blocks.extend(reminder(calendar, view, p));
    blocks
}
