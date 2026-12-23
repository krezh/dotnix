//! The Calendars view, in two columns: the calendars, each opening in place to set its reminders
//! and color, and beside them whose holidays show and the default reminders. What the config sets
//! carries a Config chip and cannot be changed here.

use super::{
    editor::{self, EDIT},
    holidays,
    motion::Gone,
    parts::{
        HELD_W, SECTION_GAP, add_button, add_card, colors, config_chip, field, foot, group, hint,
        labelled, rows, said, section, stack, with_leaving,
    },
    remind,
    runtime::{Clock, Request},
    state::{Calendar, Fault, Own, Source},
    view::{Add, Field, View},
};
use crate::{
    features::PanelCx,
    palette,
    panel::{
        AccordionRow, Block, EmptyView, Handler, Heading, InputView, Item, Opens, RowKind, RowMark,
        Tick, Trail, Unfolding,
    },
    theme::{CRITICAL, OVERLAY1},
    time,
    ui::BLOCK_GAP,
    units,
};

const EMPTY_H: f32 = 150.0;

/// How it stands, at the end of its row.
fn state(source: &Source, offline: bool) -> (String, u32) {
    if source.error.is_some() && !offline {
        ("Sync failed".to_owned(), CRITICAL)
    } else if source.synced.is_none() && source.error.is_none() {
        ("Syncing…".to_owned(), OVERLAY1)
    } else {
        (remind::state(&source.reminders.value), OVERLAY1)
    }
}

/// Where it comes from and what it holds, or why its last fetch failed.
fn about(source: &Source, offline: bool) -> (String, u32) {
    if let Some(error) = &source.error
        && !offline
    {
        let age = source.synced.map(|synced| {
            let age = (time::now() - synced).max(0).unsigned_abs();
            format!(" · {} old", units::span(age))
        });
        let error = units::capitalise(error);
        return (format!("{error}{}", age.unwrap_or_default()), CRITICAL);
    }
    let host = Some(source.host.clone()).filter(|host| !host.is_empty());
    let holds = if source.synced.is_some() {
        units::plural(source.events, "event", "events")
    } else {
        "syncing…".to_owned()
    };
    let words: Vec<String> = host.into_iter().chain([holds]).collect();
    (words.join(" · "), OVERLAY1)
}

fn remove(source: &Source, calendar: &Calendar, p: &PanelCx<'_>) -> Trail {
    let index = calendar
        .calendars
        .iter()
        .position(|each| each.key == source.key)
        .unwrap_or(0);
    let gone = source.clone();
    Trail::Remove(
        "Remove".into(),
        p.on_local::<Clock>(move |clock, view: &mut View| {
            view.motion.remove(index, Gone::Calendar(gone.clone()));
            clock.send(Request::Remove(gone.key.clone()));
        }),
    )
}

/// Opens the form that changes it, in place of what is set.
fn edit(source: &Source, own: &Own, p: &PanelCx<'_>) -> Trail {
    let (source, own) = (source.clone(), own.clone());
    Trail::Quiet(
        "Edit".into(),
        p.on_local::<Clock>(move |clock, view: &mut View| {
            view.edit(&source, &own);
            clock.send(Request::StopEditing);
        }),
    )
}

/// What an open calendar holds: what is set for it, or the form that changes it.
fn held(source: &Source, calendar: &Calendar, view: &View, p: &PanelCx<'_>) -> Vec<Block> {
    let (set, foot) = settings(source, calendar, p);
    if source.own.is_none() {
        return set.into_iter().chain([foot]).collect();
    }
    let form = view.form.as_ref().filter(|form| form.key == source.key);
    let open = form.map_or(0.0, |_| view.motion.unfolded(EDIT, view.editing));
    let (fields, ends) = form
        .filter(|_| open > 0.0)
        .map(|form| {
            (
                editor::blocks(form, calendar, HELD_W, view, p),
                vec![editor::ends(form, calendar, p)],
            )
        })
        .unwrap_or_default();
    // The foot apart, so it stays at the bottom as what is over it grows.
    [(set, fields), (vec![foot], ends)]
        .into_iter()
        .map(|(over, blocks)| {
            Block::Unfolding(Unfolding {
                width: HELD_W,
                open,
                over,
                blocks,
                ..Default::default()
            })
        })
        .collect()
}

/// What is set for a calendar, and the last line under it.
fn settings(source: &Source, calendar: &Calendar, p: &PanelCx<'_>) -> (Vec<Block>, Block) {
    let color = if source.color.fixed {
        said(
            format!("calendar-color-{}", source.key),
            format!(
                "{}, set in your config",
                units::capitalise(source.color.value)
            ),
        )
    } else {
        let key = source.key.clone();
        colors(
            &palette::NAMES,
            palette::color,
            source.color.value,
            p,
            move |clock, _, name| clock.send(Request::Color(key.clone(), name)),
        )
    };
    let (words, tint) = about(source, calendar.offline.is_some());
    let mut held = vec![
        remind::calendar(source, calendar, p),
        labelled("Color", vec![color]),
    ];
    if let Some(about) = &source.about {
        held.push(hint(
            format!("calendar-says-{}", source.key),
            about.clone(),
            OVERLAY1,
        ));
    }
    let foot = foot(Item {
        id: format!("calendar-about-{}", source.key).into(),
        title: words.into(),
        title_color: Some(tint),
        plain: true,
        wrap: tint == CRITICAL,
        trail: source.own.as_ref().map_or_else(Vec::new, |own| {
            vec![edit(source, own, p), remove(source, calendar, p)]
        }),
        ..Default::default()
    });
    (held, foot)
}

fn row(
    source: &Source,
    shown: f32,
    calendar: &Calendar,
    view: &View,
    p: &PanelCx<'_>,
) -> AccordionRow {
    let up = view.expanded.as_deref() == Some(&source.key);
    let open = view.motion.unfolded(&source.key, up);
    let on = source.shown.value;
    let (key, toggled) = (source.key.clone(), source.key.clone());
    let (words, tint) = state(source, calendar.offline.is_some());
    AccordionRow {
        id: format!("calendar-source-{}", source.key).into(),
        shown,
        kind: RowKind::Opens(Opens {
            lead: Some(RowMark::Tick(Tick {
                on,
                color: Some(palette::color(source.color.value).unwrap_or(OVERLAY1)),
                label: if on { "Hide" } else { "Show" }.into(),
                on_click: (!source.shown.fixed).then(|| {
                    p.call::<Clock>(move |clock| clock.send(Request::Shown(key.clone(), !on)))
                }),
            })),
            title: source.name.clone().into(),
            title_color: (!on).then_some(OVERLAY1),
            chip: source.own.is_none().then(config_chip),
            state: (words.into(), tint),
            on_click: p.on_local::<Clock>(move |clock, view: &mut View| {
                let editing = view.editing;
                view.toggle_row(&toggled);
                clock.edit_closed(editing, view);
            }),
            up,
            open,
            held: if open > 0.0 {
                held(source, calendar, view, p)
            } else {
                Vec::new()
            },
        }),
    }
}

/// Every calendar, those removed folding away where they were.
fn sources(calendar: &Calendar, view: &View, p: &PanelCx<'_>) -> Vec<AccordionRow> {
    fn gone(gone: &Gone) -> Option<&Source> {
        match gone {
            Gone::Calendar(source) => Some(source),
            Gone::Country(_) => None,
        }
    }
    with_leaving(
        &calendar.calendars,
        view,
        gone,
        |each| each.key.clone(),
        |each, _, shown| row(each, shown, calendar, view, p),
    )
}

/// Asks for the calendar typed in to be checked and kept.
pub fn adding(view: &View, otherwise: &'static str) -> Request {
    Request::Add {
        link: view.link.clone(),
        name: view.name.clone(),
        color: view.color,
        otherwise,
    }
}

fn submit(view: &View, calendar: &Calendar, p: &PanelCx<'_>) -> Handler {
    let otherwise = view.new_color(&calendar.calendars);
    p.on_local::<Clock>(move |clock, view: &mut View| {
        clock.send(adding(view, otherwise));
        view.retyped.clear();
    })
}

fn add(calendar: &Calendar, view: &View, p: &PanelCx<'_>) -> Block {
    let busy = calendar.adding.busy;
    let ready = !view.link.trim().is_empty() && !busy;
    let link = InputView {
        send_glyph: p.glyph("calendar-add"),
        on_send: ready.then(|| submit(view, calendar, p)),
        busy,
        wrong: view.wrong(Field::Link, Fault::Link, &calendar.adding),
        ..field(&view.link, "https://… or webcal://…", Field::Link, view, p)
    };
    let name = field(&view.name, "Name from the calendar", Field::Name, view, p);
    let about = match &calendar.adding.error {
        _ if busy => hint("calendar-add-about", "Checking the link…", OVERLAY1),
        Some(error) => hint("calendar-add-about", units::capitalise(error), CRITICAL),
        None => hint(
            "calendar-add-about",
            "Paste an ICS link, or the path of an .ics file or a folder of them. It is kept in island's encrypted database.",
            OVERLAY1,
        ),
    };
    add_card(
        Add::Calendar,
        "calendar-add",
        view,
        vec![
            Block::Input(link),
            Block::Input(name),
            colors(
                &palette::NAMES,
                palette::color,
                view.new_color(&calendar.calendars),
                p,
                |_, view, name| view.color = Some(name),
            ),
            about,
        ],
    )
}

pub const UNREAD: &str = "Cannot read the calendars added here";
pub const UNREAD_WHY: &str = "They show once the keyring is unlocked.";

fn empty(calendar: &Calendar, p: &PanelCx<'_>) -> Block {
    let view = EmptyView {
        min_width: None,
        tint: None,
        glyph: p.glyph(if calendar.unread {
            "calendar-error"
        } else {
            "calendar-none"
        }),
        title: if calendar.unread {
            UNREAD
        } else {
            "No calendars yet"
        }
        .into(),
        text: if calendar.unread {
            UNREAD_WHY
        } else if calendar.allow_adding {
            "Add one with the + above."
        } else {
            "Your config has none."
        }
        .into(),
        action: None,
        height: Some(EMPTY_H),
    };
    group("calendar-empty", 0.0, 0.0, vec![Block::Empty(view)])
}

fn calendars(calendar: &Calendar, view: &View, p: &PanelCx<'_>) -> Vec<Block> {
    let all = sources(calendar, view, p);
    let mut card = Vec::new();
    if calendar.allow_adding {
        card.push(add(calendar, view, p));
    }
    card.push(if all.is_empty() {
        empty(calendar, p)
    } else {
        rows(all)
    });
    let heading = Heading {
        add: calendar
            .allow_adding
            .then(|| add_button(Add::Calendar, "Add calendar", view, p)),
        ..Heading::new("Calendars")
    };
    let mut blocks = vec![section(heading, card)];
    if calendar.unread && !calendar.calendars.is_empty() {
        blocks.push(hint(
            "calendar-unread",
            format!("{UNREAD}. {UNREAD_WHY}"),
            CRITICAL,
        ));
    }
    if !calendar.allow_adding {
        blocks.push(hint(
            "calendar-no-adding",
            "Calendars come from your config. Adding them here is turned off there.",
            OVERLAY1,
        ));
    }
    blocks
}

pub fn blocks(calendar: &Calendar, view: &View, p: &PanelCx<'_>) -> Vec<Block> {
    vec![Block::Grid(
        2,
        [BLOCK_GAP, 0.0],
        vec![
            stack(SECTION_GAP, calendars(calendar, view, p)),
            stack(
                SECTION_GAP,
                vec![
                    holidays::section(&calendar.holidays, view, p),
                    remind::defaults(calendar, p),
                ],
            ),
        ],
    )]
}
