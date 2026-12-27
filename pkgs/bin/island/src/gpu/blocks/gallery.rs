use super::{marks::mark, sizes::ROW_RADIUS, text::empty};
use crate::{
    components::{
        empty::PANEL_H,
        gallery::{
            GalleryView, {self},
        },
        search::SELECTION_SPRING,
    },
    gpu::{
        node::{self, Node, SEMIBOLD, div, moving, text},
        panel::Easing,
        widget::tinted,
    },
    math::color,
    theme::{CARD_BORDER_ALPHA, CRUST, SUBTEXT1, SURFACE1, TEXT},
    ui::{CONTROL_RADIUS, SMALL_SIZE, TITLE_SIZE},
};

pub(super) fn gallery(view: GalleryView) -> Node {
    let title_line = (TITLE_SIZE * node::LEADING).round();
    let detail_line = (SMALL_SIZE * node::LEADING).round();
    let card_h = |lines: usize| {
        let words = (lines.max(1) as f32 * title_line + detail_line).max(gallery::MARK);
        3.0 * gallery::CARD_PAD + gallery::PICTURE_H + words
    };
    if view.cards.is_empty() {
        return div().w(560.0).child(empty(view.empty.high(PANEL_H)));
    }
    let columns = gallery::columns(view.places);
    let width = gallery::width(view.places);
    let slots = view
        .cards
        .iter()
        .map(|card| card.slot + 1)
        .max()
        .unwrap_or(0)
        .max(view.places);
    let rows = slots.div_ceil(columns).max(1);
    let heights: Vec<f32> = (0..rows)
        .map(|row| {
            view.cards
                .iter()
                .filter(|card| card.slot / columns == row)
                .map(|card| card_h(card.lines))
                .fold(card_h(1), f32::max)
        })
        .collect();
    let tops: Vec<f32> = heights
        .iter()
        .scan(0.0, |top, height| {
            let at = *top;
            *top += height + gallery::CARD_GAP;
            Some(at)
        })
        .collect();
    let whole = heights.iter().sum::<f32>() + (rows - 1) as f32 * gallery::CARD_GAP;
    let seen = if rows > gallery::ROWS {
        gallery::ROWS as f32 * card_h(1) + (gallery::ROWS - 1) as f32 * gallery::CARD_GAP
    } else {
        whole
    };
    let offset = tops[view.first_row.min(rows - 1)]
        .min(whole - seen)
        .max(0.0);
    let place = |slot: usize| {
        let (row, column) = (slot / columns, slot % columns);
        (
            column as f32 * (gallery::CARD_W + gallery::CARD_GAP),
            tops[row],
            heights[row],
        )
    };
    let pill = view.picked.map(|slot| {
        let (x, y, h) = place(slot);
        div()
            .absolute()
            .left(x)
            .top(y)
            .w(gallery::CARD_W)
            .h(h)
            .glass(ROW_RADIUS)
            .named("gallery-pick")
            .eases(Easing::Shift { x: 1.0, y: 0.0 }, x, SELECTION_SPRING)
            .eases(Easing::Shift { x: 0.0, y: 1.0 }, y, SELECTION_SPRING)
    });
    let picked = view.picked;
    let cards = view.cards.into_iter().map(|card| {
        let (x, y, h) = place(card.slot);
        let key = card.key.to_string();
        let picture = div()
            .w(gallery::PICTURE_W)
            .h(gallery::PICTURE_H)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(tinted(CRUST, 0xcc), CONTROL_RADIUS)
            .outline(tinted(SURFACE1, CARD_BORDER_ALPHA), CONTROL_RADIUS)
            .child(match card.picture {
                Some(picture) => node::picture(picture, 0.0)
                    .size_full()
                    .rounded(CONTROL_RADIUS),
                None => mark(&card.mark, 48.0, 1.0, &format!("{key}-big")),
            });
        let name = div().text_size(TITLE_SIZE).weight(SEMIBOLD);
        let name = if card.lines > 1 { name } else { name.nowrap() };
        let detail = div()
            .flex()
            .items_center()
            .gap(6.0)
            .text_size(SMALL_SIZE)
            .color(SUBTEXT1)
            .children(
                card.flag
                    .map(|flag| div().size(7.0).flex_none().bg(color(flag), 3.5)),
            )
            .child(div().nowrap().child(text(card.detail)));
        let words = div()
            .flex_1()
            .min_w(0.0)
            .col()
            .child(name.child(text(card.name)))
            .child(detail);
        let node = div()
            .absolute()
            .left(x)
            .top(y)
            .w(gallery::CARD_W)
            .h(h)
            .p(gallery::CARD_PAD)
            .col()
            .gap(gallery::CARD_PAD)
            .opacity(card.presence.clamp(0.0, 1.0))
            .named(&key)
            .eases(Easing::Shift { x: 1.0, y: 0.0 }, x, SELECTION_SPRING)
            .eases(Easing::Shift { x: 0.0, y: 1.0 }, y, SELECTION_SPRING)
            .child(picture)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(gallery::MARK_GAP)
                    .child(mark(&card.mark, gallery::MARK, 1.0, &key))
                    .child(words),
            );
        let node = match card.on_hover {
            Some(handler) => node.on_hover(handler),
            None => node,
        };
        match card.on_click {
            Some(handler) if picked != Some(card.slot) => node.hover(ROW_RADIUS).on_click(handler),
            Some(handler) => node.on_click(handler),
            None => node,
        }
    });
    let content = div()
        .w(width)
        .h(whole)
        .flex_none()
        .named("gallery-content")
        .glides()
        .eases(Easing::Shift { x: 0.0, y: -1.0 }, offset, SELECTION_SPRING)
        .children(pill)
        .children(cards);
    let grid = div()
        .w(width)
        .h(seen)
        .flex_none()
        .scrolled_to("gallery", offset)
        .soft_edges()
        .on_rows(crate::components::search::RowScroll::Steps(view.on_rows))
        .child(content);
    let caption = div()
        .w(width)
        .flex()
        .justify_center()
        .text_size(TITLE_SIZE)
        .weight(SEMIBOLD)
        .child(div().max_w(width).child(moving(view.caption)));
    let keys = (!view.keys.is_empty()).then(|| {
        div()
            .flex()
            .justify_center()
            .pt(4.0)
            .text_size(SMALL_SIZE)
            .color(SUBTEXT1)
            .gap(6.0)
            .children(
                view.keys
                    .into_iter()
                    .enumerate()
                    .flat_map(|(index, (key, does))| {
                        let parted = (index > 0).then(|| div().nowrap().child(text("·")));
                        parted.into_iter().chain([div()
                            .flex()
                            .gap(4.0)
                            .nowrap()
                            .child(div().weight(SEMIBOLD).color(TEXT).child(text(key)))
                            .child(text(does))])
                    }),
            )
    });
    div()
        .col()
        .items_center()
        .gap(gallery::GAP)
        .child(grid)
        .child(caption)
        .children(keys)
}
