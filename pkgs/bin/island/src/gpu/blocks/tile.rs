use super::{
    meter::{bar, cores, legend},
    sizes::{CAPTION, CHOSEN_ALPHA, FACT_LEADING, PAD, PILL},
    surface::{card_surface, hairline, track},
    text::{empty, facts, hero},
};
use crate::{
    components::{
        card::{self},
        tile::{self, Drive, Entry, EntryLead, Part, Tile, Volume},
    },
    gpu::{
        node::{self, Node, SEMIBOLD, div, glyph, moving, text},
        widget::tinted,
    },
    math::color,
    panel::Hero,
    theme::{OVERLAY2, SUBTEXT1, TEXT},
    ui::{CONTROL_RADIUS, PANEL_RADIUS, SMALL_SIZE},
};

const PART_GAP: f32 = 9.0;
const CHART_H: f32 = 40.0;
const TALL_CHART_H: f32 = 56.0;
const LABEL_W: f32 = 70.0;
const VALUE_W: f32 = 64.0;
const ENTRY_BLEED: f32 = 8.0;
const ENTRY_GLYPH: f32 = 16.0;

fn tile_meters(rows: Vec<tile::Meter>) -> Node {
    div().col().gap(7.0).children(rows.into_iter().map(|row| {
        div()
            .flex()
            .items_center()
            .gap(8.0)
            .text_size(CAPTION)
            .child(
                div()
                    .w(LABEL_W)
                    .flex_none()
                    .truncate()
                    .color(SUBTEXT1)
                    .child(text(row.label)),
            )
            .child(bar(row.fraction, row.color, row.mark))
            .child(
                div()
                    .min_w(VALUE_W)
                    .flex_none()
                    .flex()
                    .justify_end()
                    .nowrap()
                    .weight(SEMIBOLD)
                    .child(moving(row.value)),
            )
    }))
}

fn volumes(key: String, items: Vec<Volume>) -> Node {
    let rows = div()
        .col()
        .children(items.into_iter().enumerate().map(|(index, volume)| {
            div()
                .flex_none()
                .when(index > 0, |row| row.rule(hairline()))
                .col()
                .gap(4.0)
                .py(6.0)
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .gap(10.0)
                        .text_size(CAPTION)
                        .leading(FACT_LEADING)
                        .child(
                            div()
                                .min_w(0.0)
                                .truncate()
                                .color(SUBTEXT1)
                                .child(moving(volume.mount)),
                        )
                        .child(
                            div()
                                .flex_none()
                                .nowrap()
                                .weight(SEMIBOLD)
                                .child(moving(volume.usage)),
                        ),
                )
                .child(div().flex().child(bar(volume.fraction, volume.color, None)))
        }));
    div().flex_1().min_h(0.0).scrolls(key).child(rows)
}

fn drives(items: Vec<Drive>) -> Node {
    div()
        .flex_none()
        .col()
        .gap(10.0)
        .pt(12.0)
        .rule(hairline())
        .child(
            div()
                .text_size(11.0)
                .weight(SEMIBOLD)
                .color(OVERLAY2)
                .child(text("Drives")),
        )
        .children(items.into_iter().map(|drive| {
            let total: f32 = drive
                .segments
                .iter()
                .map(|segment| segment.weight)
                .sum::<f32>()
                .max(f32::EPSILON);
            div()
                .col()
                .gap(6.0)
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .gap(10.0)
                        .text_size(CAPTION)
                        .color(SUBTEXT1)
                        .child(div().min_w(0.0).truncate().child(text(drive.name)))
                        .child(
                            div()
                                .flex_none()
                                .weight(SEMIBOLD)
                                .color(TEXT)
                                .child(text(drive.size).nowrap()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap(2.0)
                        .h(8.0)
                        .clip()
                        .bg(track(), PILL)
                        .children(drive.segments.into_iter().map(move |segment| {
                            let piece = div().h_full().w(0.0).grow(segment.weight / total);
                            match segment.color {
                                Some(tint) => piece.bg(color(tint), 0.0),
                                None => piece,
                            }
                        })),
                )
        }))
}

fn entry_node(entry: Entry) -> Node {
    let clickable = entry.on_click.is_some();
    let lead = entry.lead.map(|lead| match lead {
        EntryLead::Glyph(path, tint) => div()
            .size(ENTRY_GLYPH)
            .flex_none()
            .children(path.map(|path| glyph(path, ENTRY_GLYPH, tint))),
        EntryLead::Dot(tint) => div().size(7.0).flex_none().bg(color(tint), PILL),
    });
    let content = div()
        .flex()
        .items_center()
        .gap(10.0)
        .px(ENTRY_BLEED)
        .py(5.0)
        .children(lead)
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .col()
                .leading(FACT_LEADING)
                .child(
                    div()
                        .truncate()
                        .text_size(SMALL_SIZE)
                        .leading(FACT_LEADING)
                        .weight(SEMIBOLD)
                        .when_some(entry.title_color, Node::color)
                        .child(text(entry.title)),
                )
                .when(!entry.detail.is_empty(), |words| {
                    words.child(
                        div()
                            .truncate()
                            .text_size(11.0)
                            .leading(FACT_LEADING)
                            .color(OVERLAY2)
                            .child(moving(entry.detail)),
                    )
                }),
        )
        .when(!entry.value.is_empty(), |line| {
            line.child(
                div()
                    .flex_none()
                    .nowrap()
                    .text_size(CAPTION)
                    .weight(SEMIBOLD)
                    .color(entry.value_color)
                    .child(moving(entry.value)),
            )
        });
    let row = div().flex_none().child(content);
    let row = match entry.chosen {
        Some(tint) => row.bg(tinted(tint, CHOSEN_ALPHA), CONTROL_RADIUS),
        None => row,
    };
    let row = if clickable {
        row.hover(CONTROL_RADIUS)
    } else {
        row
    };
    match entry.on_click {
        Some(handler) => row.on_click(handler),
        None => row,
    }
}

pub(super) fn part(part: Part, id: &str, index: usize, span: usize) -> Node {
    match part {
        Part::Chart {
            series,
            grow,
            phase,
        } => div()
            .when(grow, |area| area.flex_1().min_h(CHART_H))
            .when(!grow, |area| {
                area.flex_none()
                    .h(if span > 1 { TALL_CHART_H } else { CHART_H })
            })
            .child(node::chart(series, phase).absolute().inset(0.0)),
        Part::Cores { loads, color } => cores(loads, color),
        Part::Meters {
            rows,
            scroll: false,
        } => tile_meters(rows).flex_none(),
        Part::Meters { rows, scroll: true } => div()
            .flex_1()
            .min_h(0.0)
            .scrolls(format!("{id}-meters-{index}"))
            .child(tile_meters(rows)),
        Part::Legend(items) => legend(items).flex_none(),
        Part::Facts(items) => facts(
            items
                .into_iter()
                .map(|(label, value)| (label, value, None))
                .collect(),
        )
        .flex_none(),
        Part::Hero { name, lines } => hero(
            Hero {
                lead: None,
                name,
                lines,
                heading: false,
            },
            id,
        )
        .flex_none(),
        Part::Volumes(items) => volumes(format!("{id}-volumes"), items),
        Part::Drives(items) => drives(items),
        Part::Entries { entries, scroll } => {
            let list = div()
                .mx(-ENTRY_BLEED)
                .col()
                .gap(2.0)
                .glides()
                .children(entries.into_iter().map(entry_node));
            if scroll {
                div()
                    .flex_1()
                    .min_h(0.0)
                    .scrolls(format!("{id}-entries-{index}"))
                    .child(list)
            } else {
                list.flex_none()
            }
        }
        Part::Empty(view) => empty(view).grow(1.0),
        Part::Spacer => div().flex_1(),
    }
}

fn tile_node(tile: Tile) -> Node {
    let Tile {
        id,
        span,
        title,
        on_click,
        parts,
    } = tile;
    let mut parts = parts.into_iter().enumerate();
    let top: Vec<Node> = parts
        .by_ref()
        .take_while(|(_, piece)| !matches!(piece, Part::Spacer))
        .map(|(index, piece)| part(piece, &id, index, span))
        .collect();
    let bottom: Vec<Node> = parts
        .map(|(index, piece)| part(piece, &id, index, span))
        .collect();
    let node = card_surface()
        .w(card::Size::Small.width())
        .h(tile::height(span))
        .flex_none()
        .clip()
        .p(PAD)
        .col()
        .gap(PART_GAP)
        .children(title.map(|(words, value)| {
            div()
                .flex_none()
                .flex()
                .items_baseline()
                .justify_between()
                .gap(12.0)
                .child(div().text_size(15.0).weight(SEMIBOLD).child(text(words)))
                .children(value.map(|value| {
                    div()
                        .text_size(15.0)
                        .weight(SEMIBOLD)
                        .nowrap()
                        .color(value.color)
                        .child(moving(value.text))
                }))
        }))
        .children(top)
        .when(!bottom.is_empty(), |tile| {
            tile.child(
                div()
                    .flex_1()
                    .min_h(0.0)
                    .col()
                    .justify_end()
                    .gap(PART_GAP)
                    .children(bottom),
            )
        });
    match on_click {
        Some(handler) => node.hover(PANEL_RADIUS).on_click(handler),
        None => node,
    }
}

pub(super) fn board(columns: Vec<Vec<Tile>>) -> Node {
    div()
        .flex()
        .justify_center()
        .items_start()
        .gap(card::GAP)
        .children(columns.into_iter().map(|column| {
            div()
                .col()
                .gap(card::GAP)
                .children(column.into_iter().map(tile_node))
        }))
}
