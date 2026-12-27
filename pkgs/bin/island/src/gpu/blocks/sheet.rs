use super::{
    buttons::buttons_shown,
    item::trail_node,
    marks::flags,
    sizes::{BADGE_RADIUS, FLAG_GAP, ROW_RADIUS, WASH_ALPHA},
    surface::card_surface,
};
use crate::{
    components::search::{RowIcon, Sheet, SheetCard, SheetRow},
    gpu::{
        node::{Node, SEMIBOLD, div, glyph, moving, text},
        widget::tinted,
    },
    panel::ButtonRow,
    theme::{OVERLAY2, SUBTEXT1, TEXT},
    ui::{SMALL_SIZE, TEXT_SIZE},
};

const SHEET_COLUMNS: usize = 3;
const SHEET_GAP: f32 = 12.0;
const SHEET_HEAD_H: f32 = 30.0;
const SHEET_ROW_H: f32 = 34.0;
const SHEET_PAD: f32 = 8.0;
const SHEET_ICON: f32 = 24.0;
const SHEET_GLYPH: f32 = 14.0;

/// The cards of a sheet shared between columns of about the same height, scrolled to keep the
/// selected row in view while the keys move it.
pub(super) fn sheet_node(sheet: Sheet, width: f32, height: f32) -> Node {
    let row_h = |row: &SheetRow| SHEET_ROW_H * if row.line.is_some() { 2.0 } else { 1.0 };
    let card_h = |card: &SheetCard| {
        SHEET_HEAD_H + 2.0 * SHEET_PAD + card.rows.iter().map(row_h).sum::<f32>()
    };
    let mut heights = [0.0_f32; SHEET_COLUMNS];
    let mut columns: [Vec<Node>; SHEET_COLUMNS] = Default::default();
    let mut selected_at = None;
    for card in sheet.cards {
        let column = (0..SHEET_COLUMNS)
            .min_by(|a, b| heights[*a].total_cmp(&heights[*b]))
            .unwrap_or(0);
        let top = heights[column];
        let mut y = top + SHEET_PAD + SHEET_HEAD_H;
        for row in &card.rows {
            if row.selected {
                selected_at = Some(y + SHEET_ROW_H / 2.0);
            }
            y += row_h(row);
        }
        heights[column] += card_h(&card) + SHEET_GAP;
        columns[column].push(sheet_card(card));
    }
    let content = heights.iter().copied().fold(0.0, f32::max) - SHEET_GAP;
    let grid =
        div()
            .w(width)
            .flex()
            .items_start()
            .gap(SHEET_GAP)
            .children(columns.into_iter().map(|cards| {
                div()
                    .flex_1()
                    .min_w(0.0)
                    .col()
                    .gap(SHEET_GAP)
                    .children(cards)
            }));
    let frame = div().w(width).h(height).soft_edges();
    let frame = match (sheet.follow, selected_at) {
        (true, Some(at)) => frame
            .scrolled_to(
                "search-sheet",
                (at - height / 2.0).clamp(0.0, (content - height).max(0.0)),
            )
            .on_rows(crate::components::search::RowScroll::Steps(sheet.on_scroll)),
        _ => frame.scrolls("search-sheet"),
    };
    frame.child(grid)
}

fn sheet_card(card: SheetCard) -> Node {
    let icon = match card.icon {
        RowIcon::Tinted(path, tint) => Some(
            div()
                .size(SHEET_ICON)
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .bg(tinted(tint, WASH_ALPHA), BADGE_RADIUS)
                .child(glyph(path, SHEET_GLYPH, tint)),
        ),
        _ => None,
    };
    let head = div()
        .flex_none()
        .h(SHEET_HEAD_H)
        .px(6.0)
        .flex()
        .items_center()
        .gap(8.0)
        .children(icon)
        .child(
            div()
                .flex_1()
                .min_w(0.0)
                .truncate()
                .text_size(TEXT_SIZE)
                .weight(SEMIBOLD)
                .child(text(card.title)),
        )
        .child(
            div()
                .flex_none()
                .text_size(SMALL_SIZE)
                .color(OVERLAY2)
                .child(moving(card.count).nowrap()),
        );
    card_surface().col().p(SHEET_PAD).child(head).child(
        div()
            .col()
            .glides()
            .children(card.rows.into_iter().map(sheet_row)),
    )
}

fn sheet_row(row: SheetRow) -> Node {
    let tint = if row.selected { TEXT } else { SUBTEXT1 };
    let name = div()
        .flex_1()
        .min_w(0.0)
        .flex()
        .items_center()
        .gap(FLAG_GAP)
        .child(
            div()
                .min_w(0.0)
                .truncate()
                .text_size(TEXT_SIZE)
                .color(tint)
                .child(text(row.name)),
        )
        .when(!row.flags.is_empty(), |name| name.child(flags(row.flags)));
    let line = div()
        .flex_none()
        .h(SHEET_ROW_H)
        .px(6.0)
        .flex()
        .items_center()
        .gap(10.0)
        .child(name)
        .children(row.trail.into_iter().map(trail_node))
        .on_click(row.on_click)
        .on_hover(row.on_hover);
    let line = if row.selected {
        line.glass(ROW_RADIUS)
    } else {
        line.hover(ROW_RADIUS)
    };
    let under = row.line.map(|(words, button)| {
        div()
            .flex_none()
            .h(SHEET_ROW_H)
            .px(6.0)
            .flex()
            .items_center()
            .gap(8.0)
            .child(
                div()
                    .flex_1()
                    .min_w(0.0)
                    .truncate()
                    .mono()
                    .text_size(SMALL_SIZE)
                    .color(OVERLAY2)
                    .child(text(words)),
            )
            .child(buttons_shown(
                ButtonRow {
                    lead: None,
                    buttons: vec![button],
                    compact: true,
                    indent: 0.0,
                    menu: None,
                    end: false,
                    fill: false,
                    labels: false,
                },
                true,
            ))
    });
    div().col().child(line).children(under)
}
