use super::{
    buttons::buttons,
    item::lead_node,
    marks::mark,
    sizes::{BADGE_RADIUS, CAPTION, FACT_LEADING},
};
use crate::{
    components::{
        badge::Mark,
        empty::EmptyView,
        text::{BODY_LINE, BODY_SIZE, Text, Tone},
    },
    gpu::{
        node::{self, BOLD, Node, SEMIBOLD, div, glyph, moving, text},
        widget::tinted,
    },
    math::color,
    panel::{ButtonRow, Hero, IconButton, SharedString, Warning},
    theme::{ACCENT, ACCENT_TINT_ALPHA, ON_ACCENT, OVERLAY1, OVERLAY2, SUBTEXT1, TEXT, TINT},
    tooltip::{Row, Tooltip},
    ui::{CONTROL_RADIUS, HEADING_SIZE, SMALL_SIZE, TEXT_SIZE},
};

const HERO_LEADING: f32 = 1.4;
const HERO_LEAD_GAP: f32 = 14.0;
const NOTE_PAD: f32 = 14.0;
/// A note held to a width keeps room for a second line.
const HELD_NOTE_LINE: f32 = 20.0;

pub(in crate::gpu) fn text_block(content: &Text) -> Node {
    let node = match content.tone {
        Tone::Heading => div()
            .text_size(SMALL_SIZE)
            .weight(SEMIBOLD)
            .color(SUBTEXT1)
            .child(text(content.text.clone())),
        Tone::Caption(tint) => div()
            .text_size(CAPTION)
            .weight(SEMIBOLD)
            .color(tint)
            .child(moving(content.text.clone())),
        Tone::Note => div()
            .w_full()
            .py(NOTE_PAD)
            .when(content.min_width.is_some(), |note| {
                note.pb(NOTE_PAD + HELD_NOTE_LINE)
            })
            .flex()
            .justify_center()
            .text_size(SMALL_SIZE)
            .color(SUBTEXT1)
            .child(moving(content.text.clone())),
        Tone::Body | Tone::Reading => {
            let reading = matches!(content.tone, Tone::Reading);
            let (size, line) = if reading {
                (TEXT_SIZE, 22.0)
            } else {
                (BODY_SIZE, BODY_LINE)
            };
            let words = if content.spans.is_empty() && content.links.is_empty() {
                match content.lines {
                    Some(most) => node::clamped(content.text.clone(), most),
                    None => text(content.text.clone()),
                }
            } else {
                node::styled(
                    content.text.clone(),
                    content.spans.clone(),
                    content.links.clone(),
                    content.lines,
                )
            };
            div()
                .line(line)
                .text_size(size)
                .when(reading, |prose| prose.weight(400))
                .when_some(content.color, Node::color)
                .when_some(content.lines, |body, most| {
                    body.max_h(line * most as f32).clip()
                })
                .child(words)
        }
    };
    node.when_some(content.min_width, Node::min_w)
        .when_some(content.max_width, |node, width| {
            node.max_w(width).truncate()
        })
}

pub(super) fn empty(view: EmptyView) -> Node {
    const GLYPH: f32 = 30.0;
    /// A tinted glyph's tile, as big as a tool's header lead.
    const MARK: f32 = 36.0;
    /// Wider words wrap.
    const TEXT_W: f32 = 300.0;
    let action = view.action.map(|action| {
        buttons(ButtonRow {
            lead: None,
            buttons: vec![IconButton {
                glyph: action.glyph,
                color: Some(ACCENT),
                label: action.label,
                active: true,
                badge: None,
                enabled: true,
                busy: false,
                on_click: action.on_click,
            }],
            compact: false,
            indent: 0.0,
            menu: None,
            end: false,
            fill: false,
            labels: true,
        })
        .mt(8.0)
    });
    div()
        .w_full()
        .when_some(view.height, |space, height| space.h(height))
        .when_some(view.min_width, Node::min_w)
        .col()
        .items_center()
        .justify_center()
        .gap(6.0)
        .children(view.glyph.map(|path| {
            match view.tint {
                Some(tint) => div()
                    .mb(4.0)
                    .size(MARK)
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(tinted(tint, ACCENT_TINT_ALPHA), CONTROL_RADIUS)
                    .child(mark(&Mark::Glyph(path, tint), MARK, 0.55, "empty")),
                None => div().mb(4.0).child(glyph(path, GLYPH, OVERLAY1)),
            }
        }))
        .child(
            div()
                .text_size(TEXT_SIZE)
                .weight(SEMIBOLD)
                .color(TEXT)
                .child(text(view.title)),
        )
        .when(!view.text.is_empty(), |space| {
            space.child(
                div()
                    .max_w(TEXT_W)
                    .col()
                    .items_center()
                    .text_size(SMALL_SIZE)
                    .color(OVERLAY1)
                    .centred_lines()
                    .child(text(view.text)),
            )
        })
        .children(action)
}

/// One line of a warning, however many it was given; the rest shows in its tooltip.
pub(super) fn warning(warning: Warning) -> Node {
    let tint = warning.color;
    let full = Tooltip::fact(Row::new(warning.label.clone(), tint, warning.value.clone()))
        .glyph(warning.glyph.as_deref(), tint);
    let value: SharedString = warning
        .value
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .into();
    let chip = div()
        .flex()
        .items_center()
        .min_w(0.0)
        .max_w_share(1.0)
        .h(30.0)
        .pl(6.0)
        .pr(12.0)
        .gap(7.0)
        .text_size(12.0)
        .weight(SEMIBOLD)
        .bg(tinted(tint, ACCENT_TINT_ALPHA / 2), CONTROL_RADIUS)
        .child(
            div()
                .size(20.0)
                .flex()
                .items_center()
                .justify_center()
                .bg(color(tint), BADGE_RADIUS)
                .children(warning.glyph.map(|path| glyph(path, 14.0, ON_ACCENT))),
        )
        .child(div().flex_none().child(moving(warning.label).nowrap()))
        .child(
            div()
                .min_w(0.0)
                .truncate()
                .color(tint)
                .child(moving(value).nowrap()),
        )
        .tip(full);
    match warning.on_click {
        Some(handler) => chip.hover(CONTROL_RADIUS).on_click(handler),
        None => chip,
    }
}

pub(super) fn facts(items: Vec<(SharedString, SharedString, Option<u32>)>) -> Node {
    let mut rows = Vec::new();
    let mut items = items.into_iter().peekable();
    while items.peek().is_some() {
        let row: Vec<_> = items.by_ref().take(3).collect();
        rows.push(
            div()
                .flex()
                .gap(6.0)
                .children(row.into_iter().map(|(label, value, tint)| {
                    div()
                        .flex_1()
                        .min_w(0.0)
                        .px(8.0)
                        .py(4.0)
                        .bg(tinted(TINT, 0x0d), 9.0)
                        .col()
                        .leading(FACT_LEADING)
                        .child(
                            div()
                                .text_size(10.5)
                                .leading(FACT_LEADING)
                                .color(OVERLAY2)
                                .child(text(label)),
                        )
                        .child(
                            div()
                                .text_size(SMALL_SIZE)
                                .leading(FACT_LEADING)
                                .weight(SEMIBOLD)
                                .when_some(tint, Node::color)
                                .truncate()
                                .child(moving(value)),
                        )
                })),
        );
    }
    div().col().gap(6.0).children(rows)
}

pub(super) fn hero(hero: Hero, at: &str) -> Node {
    let Hero {
        lead,
        name,
        lines,
        heading,
    } = hero;
    let words = |line: SharedString| if heading { moving(line) } else { text(line) };
    let named = if heading {
        div()
            .text_size(HEADING_SIZE)
            .weight(SEMIBOLD)
            .truncate()
            .child(words(name))
    } else {
        div().text_size(20.0).weight(BOLD).child(words(name))
    };
    let column = div()
        .flex_1()
        .min_w(0.0)
        .col()
        .gap(if heading { 3.0 } else { 4.0 })
        .child(named)
        .child(
            div()
                .col()
                .text_size(if heading { SMALL_SIZE } else { CAPTION })
                .leading(HERO_LEADING)
                .color(if heading { OVERLAY2 } else { SUBTEXT1 })
                .children(
                    lines
                        .into_iter()
                        .map(|line| div().truncate().child(words(line))),
                ),
        );
    match lead {
        Some(lead) => div()
            .flex()
            .items_center()
            .gap(HERO_LEAD_GAP)
            .child(lead_node(lead, at))
            .child(column),
        None => column,
    }
}
