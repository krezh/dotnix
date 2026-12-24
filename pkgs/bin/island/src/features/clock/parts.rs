//! What the Calendars view's two columns are built from: sections under their headings, labelled
//! controls, and lines of words.

use super::{
    motion::{Gone, Leaving},
    panel::INNER_W,
    runtime::Clock,
    view::{Add, Field, View},
};
use crate::{
    components::{accordion::HELD_INSET, card::Look},
    features::PanelCx,
    panel::{
        Accordion, AccordionRow, AddButton, Block, Chip, FrameView, Handler, Heading, InputView,
        Item, RowKind, SharedString, Swatch, Swatches, Unfolding,
    },
    theme::{OVERLAY1, OVERLAY2, SUBTEXT0, SUBTEXT1, TEAL},
    ui::BLOCK_GAP,
    units,
};

pub const COLUMN_W: f32 = (INNER_W - BLOCK_GAP) / 2.0;
/// What an open row holds.
pub const HELD_W: f32 = COLUMN_W - 2.0 * HELD_INSET;
/// Between a section's card and the next section's heading.
pub const SECTION_GAP: f32 = 14.0;
const HEADING_GAP: f32 = 4.0;
const LABEL_GAP: f32 = 6.0;
const ADD_PAD: f32 = 10.0;
/// Under the card that adds, over the rows it adds to.
const ADD_BELOW: f32 = 8.0;
/// As tall as the buttons that may end it.
const FOOT_H: f32 = 28.0;

/// One under another, `gap` apart.
pub fn stack(gap: f32, blocks: Vec<Block>) -> Block {
    Block::Grid(1, [0.0, gap], blocks)
}

pub fn section(heading: Heading, blocks: Vec<Block>) -> Block {
    stack(
        HEADING_GAP,
        vec![Block::Heading(heading), stack(0.0, blocks)],
    )
}

pub fn labelled(label: &'static str, mut blocks: Vec<Block>) -> Block {
    blocks.insert(0, Block::caption(label, OVERLAY2));
    stack(LABEL_GAP, blocks)
}

pub fn config_chip() -> Chip {
    Chip::new("Config", TEAL)
}

pub fn group(id: &'static str, pad: f32, gap: f32, blocks: Vec<Block>) -> Block {
    Block::Frame(FrameView::new(id, Look::Group { pad, gap }), blocks)
}

/// `text` being typed into `field`.
pub fn field(
    text: &str,
    placeholder: impl Into<SharedString>,
    field: Field,
    view: &View,
    p: &PanelCx<'_>,
) -> InputView {
    InputView {
        text: text.to_owned().into(),
        placeholder: placeholder.into(),
        max_lines: 1,
        slim: true,
        send_glyph: None,
        on_send: None,
        busy: false,
        on_stop: None,
        focused: view.field == field,
        on_focus: Some(p.on_local::<Clock>(move |_, view: &mut View| view.field = field)),
        ..Default::default()
    }
}

/// A `row` for each of `all`, those removed folding away where they were. It is told its place,
/// if it is still there, and how much of it shows.
pub fn with_leaving<T>(
    all: &[T],
    view: &View,
    gone: fn(&Gone) -> Option<&T>,
    key: impl Fn(&T) -> String,
    row: impl Fn(&T, Option<usize>, f32) -> AccordionRow,
) -> Vec<AccordionRow> {
    let leaving: Vec<(&Leaving, &T)> = view
        .motion
        .leaving
        .iter()
        .filter_map(|leaving| Some((leaving, gone(&leaving.gone)?)))
        .collect();
    let mut rows: Vec<AccordionRow> = all
        .iter()
        .filter(|each| !leaving.iter().any(|(_, gone)| key(gone) == key(each)))
        .enumerate()
        .map(|(index, each)| row(each, Some(index), view.motion.rise(&key(each))))
        .collect();
    for (leaving, gone) in leaving {
        let row = row(gone, None, leaving.fold.value());
        rows.insert(leaving.index.min(rows.len()), row);
    }
    rows
}

pub fn rows(rows: Vec<AccordionRow>) -> Block {
    Block::Accordion(Accordion {
        width: COLUMN_W,
        rows,
    })
}

/// A row that is only a line.
pub fn line(item: Item) -> AccordionRow {
    AccordionRow {
        id: item.id.clone(),
        shown: 1.0,
        kind: RowKind::Line(Item {
            plain: true,
            title_color: Some(SUBTEXT0),
            ..item
        }),
    }
}

/// Quiet words that wrap.
pub fn hint(id: impl Into<SharedString>, words: impl Into<SharedString>, color: u32) -> Block {
    Block::Item(
        Item {
            id: id.into(),
            title: words.into(),
            title_color: Some(color),
            plain: true,
            wrap: true,
            ..Default::default()
        },
        Vec::new(),
    )
}

/// What the config sets, in place of the controls that would change it.
pub fn said(id: String, words: String) -> Block {
    Block::Item(
        Item {
            id: id.into(),
            title: words.into(),
            title_color: Some(SUBTEXT1),
            wrap: true,
            ..Default::default()
        },
        Vec::new(),
    )
}

/// The last line of an open row.
pub fn foot(item: Item) -> Block {
    Block::Item(
        Item {
            title_color: item.title_color.or(Some(OVERLAY1)),
            min_height: Some(FOOT_H),
            ..item
        },
        Vec::new(),
    )
}

/// `names`, each drawn as `tint` says.
pub fn colors(
    names: &'static [&'static str],
    tint: fn(&str) -> Option<u32>,
    current: &str,
    p: &PanelCx<'_>,
    pick: impl Fn(&Clock, &mut View, &'static str) + Clone + 'static,
) -> Block {
    Block::Swatches(Swatches {
        colors: names
            .iter()
            .map(|&name| {
                let pick = pick.clone();
                Swatch {
                    color: tint(name).unwrap_or(OVERLAY1),
                    label: units::capitalise(name).into(),
                    on_click: p.on_local::<Clock>(move |clock, view: &mut View| {
                        pick(clock, view, name);
                    }),
                }
            })
            .collect(),
        selected: names.iter().position(|name| *name == current),
    })
}

/// The + of a heading, opening the card that adds.
pub fn add_button(add: Add, label: &'static str, view: &View, p: &PanelCx<'_>) -> AddButton {
    let open = view.adding == Some(add);
    AddButton {
        glyph: p.glyph("calendar-add"),
        label: if open { "Close" } else { label }.into(),
        open,
        on_click: toggle_add(add, p),
    }
}

fn toggle_add(add: Add, p: &PanelCx<'_>) -> Handler {
    p.on_local::<Clock>(move |clock, view: &mut View| {
        let (before, editing) = (view.adding, view.editing);
        if before == Some(add) {
            view.close_add();
        } else {
            view.open_add(add);
        }
        clock.add_closed(before);
        clock.edit_closed(editing, view);
    })
}

/// The card that adds, opening between a heading and its rows.
pub fn add_card(add: Add, id: &'static str, view: &View, blocks: Vec<Block>) -> Block {
    Block::Unfolding(Unfolding {
        width: COLUMN_W,
        open: view.motion.unfolded(add.key(), view.adding == Some(add)),
        below: ADD_BELOW,
        blocks: vec![group(id, ADD_PAD, ADD_PAD, blocks)],
        ..Default::default()
    })
}
