//! An event opened from its row: its title and what to do with it along the top, its facts on the
//! left, and what it says of itself in a card on the right.

use std::ops::Range;

use chrono::NaiveDate;

use super::{
    agenda::{NO_REPLY, left, mark, standing},
    facts::{self, Fact},
    links,
    panel::{INNER_W, MONTH_W, placed},
    runtime::Clock,
    state::{Calendar, Event},
    view::{BODY_H, STRIP_H, View},
    words,
};
use crate::{
    components::card::{Look, RAISED_PAD},
    copy,
    features::PanelCx,
    launch, palette,
    panel::{
        Block, Button, Chip, FrameView, HeaderLead, Item, Lead, Mark, Place, Split, Text,
        TextStyle, Tone, Views, on,
    },
    theme::{ACCENT, OVERLAY2, SUBTEXT1, YELLOW},
    ui::TITLE_SIZE,
};

const LEAD: f32 = 40.0;
const FACT_GLYPH: f32 = 16.0;
/// Across and down.
const FACT_GAPS: [f32; 2] = [24.0, 12.0];
/// In line with what the month and the list start with.
const FACTS_INSET: f32 = 8.0;
/// Between the top and what is under it, past a page's usual gap.
const UNDER_TOP: f32 = 4.0;
/// As tall as the day it grows out of, less its own taller top.
const ROOM_H: f32 = BODY_H + STRIP_H - LEAD;
const FACTS_H: f32 = ROOM_H - UNDER_TOP;

/// Words with the ranges in `links` opening them, the rest in `color`.
fn linked(words: String, links: Vec<(Range<usize>, String)>, color: u32) -> Block {
    let mut spans = Vec::new();
    let mut from = 0;
    let plain = TextStyle {
        color: Some(color),
        ..TextStyle::default()
    };
    for (range, _) in &links {
        if from < range.start {
            spans.push((from..range.start, plain));
        }
        spans.push((
            range.clone(),
            TextStyle {
                link: true,
                ..TextStyle::default()
            },
        ));
        from = range.end;
    }
    if from < words.len() {
        spans.push((from..words.len(), plain));
    }
    let mut text = Text::new(Tone::Body, words);
    text.spans = spans;
    text.links = links;
    Block::Text(text)
}

fn fact(fact: Fact, p: &PanelCx<'_>) -> Block {
    let mut held = Vec::new();
    if !fact.files.is_empty() {
        let mut names = String::new();
        let mut links = Vec::new();
        for file in fact.files {
            if !names.is_empty() {
                names.push('\n');
            }
            let from = names.len();
            names.push_str(&file.name);
            links.push((from..names.len(), file.link));
        }
        held.push(linked(names, links, SUBTEXT1));
    }
    Block::Item(
        Item {
            id: format!("calendar-fact-{}", fact.glyph).into(),
            lead: p.glyph(fact.glyph).map(|path| Lead {
                mark: Some(Mark::Glyph(path, fact.color)),
                size: Some(FACT_GLYPH),
                top: true,
                whole: true,
                ..Lead::default()
            }),
            title: fact.title.into(),
            note: fact.note.into(),
            plain: true,
            wrap: true,
            ..Item::default()
        },
        held,
    )
}

/// What stands over its title: its calendar and how it stands, then what still needs an answer and
/// how soon it is.
fn over(
    event: &Event,
    calendar: &Calendar,
    day: NaiveDate,
    now: i64,
) -> (String, Vec<(String, u32)>) {
    let line = Some(calendar.name(event).to_owned())
        .filter(|name| !name.is_empty())
        .into_iter()
        .chain(words::day_progress(event, day))
        .chain(standing(event).map(str::to_owned))
        .collect::<Vec<_>>()
        .join(" · ");
    let mut after = Vec::new();
    let mut say = |words: String, color: u32| {
        if !(line.is_empty() && after.is_empty()) {
            after.push((" ·".to_owned(), OVERLAY2));
        }
        after.push((format!(" {words}"), color));
    };
    if event.unanswered(now) {
        say(NO_REPLY.to_owned(), YELLOW);
    }
    if event.ends() <= now {
        say("Over".to_owned(), OVERLAY2);
    } else if let Some(left) = left(event, now) {
        say(left, ACCENT);
    } else if !event.all_day() && day == View::today() {
        say(words::until(event.starts(), now), OVERLAY2);
    }
    (line, after)
}

fn buttons(event: &Event, calendar: &Calendar, now: i64, p: &PanelCx<'_>) -> Vec<Button> {
    let mut buttons = Vec::new();
    let links = &event.about.links;
    if let Some(link) = links.meeting().cloned() {
        buttons.push(
            Button::new(
                "Join",
                on(move |_| launch::open(&link, "the event's meeting")),
            )
            .glyph(p.glyph("calendar-join"))
            .labelled()
            .active(!event.muted(now)),
        );
    }
    if let Some(link) = links.other().cloned() {
        buttons.push(
            Button::new(
                "Open link",
                on(move |_| launch::open(&link, "the event's link")),
            )
            .glyph(p.glyph("calendar-link"))
            .labelled(),
        );
    }
    if let Some(maps) = calendar.map(event) {
        buttons.push(
            Button::new(
                "Maps",
                on(move |_| launch::open(&maps, "the event's location")),
            )
            .glyph(p.glyph("calendar-maps"))
            .labelled(),
        );
    }
    if let Some(location) = event.location.clone() {
        buttons.push(
            Button::new("Copy location", on(move |_| copy::text(location.clone())))
                .glyph(p.glyph("calendar-copy"))
                .labelled(),
        );
    }
    buttons
}

fn description(event: &Event, words: &str) -> Block {
    let room = FACTS_H - 2.0 * RAISED_PAD;
    Block::Frame(
        FrameView {
            min_height: Some(FACTS_H),
            ..FrameView::new("calendar-description", Look::Raised { urgent: false })
        },
        vec![Block::Scrolled(
            format!("calendar-description-{}", event.key).into(),
            room,
            vec![linked(words.to_owned(), links::find(words), SUBTEXT1)],
        )],
    )
}

/// The event in place of the day it is opened from.
pub fn page(
    event: &Event,
    calendar: &Calendar,
    day: NaiveDate,
    now: i64,
    p: &PanelCx<'_>,
) -> (Views, Vec<Block>) {
    let color = calendar.color(event);
    let (overline, after) = over(event, calendar, day, now);
    let top = Views {
        lead: Some(HeaderLead {
            mark: Some(mark(event, color, p).unwrap_or_else(|| {
                Mark::Letter(
                    event.title.chars().take(1).collect::<String>().into(),
                    color,
                )
            })),
            size: LEAD,
            overline: overline.into(),
            after: after
                .into_iter()
                .map(|(words, color)| (words.into(), color))
                .collect(),
            title: event.title.clone().into(),
            detail: Default::default(),
            title_size: Some(TITLE_SIZE),
            title_color: None,
            on_click: None,
            on_point: None,
        }),
        tabs: Vec::new(),
        selected: 0,
        on_select: p.on_local_with::<Clock, usize>(|_, _: &mut View, _| {}),
        picks: Vec::new(),
        segments: None,
        field: None,
        buttons: buttons(event, calendar, now, p),
        icons: Vec::new(),
        passing: None,
        back: Some(p.on_local::<Clock>(|_, view: &mut View| view.back())),
        status: None,
        centered: false,
    };
    let mut facts: Vec<Block> = facts::of(event, color, View::today())
        .into_iter()
        .map(|each| fact(each, p))
        .collect();
    let categories = &event.about.categories;
    if !categories.is_empty() {
        facts.push(Block::Chips(
            categories
                .iter()
                .map(|name| Chip::new(name.clone(), palette::hashed(name)))
                .collect(),
        ));
    }
    let facts = |columns: usize| {
        Block::Scrolled(
            format!("calendar-facts-{}", event.key).into(),
            FACTS_H,
            vec![Block::Grid(columns, FACT_GAPS, facts)],
        )
    };
    let body = match &event.description {
        Some(words) => Block::Columns(
            Split::Lead {
                width: MONTH_W - FACTS_INSET,
                height: FACTS_H,
            },
            vec![facts(1), description(event, words)],
        ),
        None => facts(2),
    };
    // In from the left alone.
    let place = Place {
        inset: FACTS_INSET / 2.0,
        offset: FACTS_INSET / 2.0,
        y: UNDER_TOP,
        height: FACTS_H,
        opacity: 1.0,
        drawn: None,
        covers: Default::default(),
        leaving: false,
    };
    (top, vec![placed(INNER_W, ROOM_H, vec![(place, body)])])
}

#[cfg(test)]
#[path = "opened_test.rs"]
mod tests;
