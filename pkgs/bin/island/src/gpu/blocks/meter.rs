use super::{
    marks::ring,
    sizes::{CAPTION, PAD, PILL},
    slider::slider,
    surface::track,
};
use crate::{
    components::{
        button::FILL_SPRING,
        card::{self},
        meter::{Meter, Shape},
        slider::Slider,
    },
    gpu::{
        node::{self, Node, SEMIBOLD, div, glyph, moving, text},
        panel::Easing,
        widget::tinted,
    },
    math::color,
    panel::SharedString,
    stage::CONTENT_IN,
    theme::{ACCENT_TINT_ALPHA, OVERLAY2, SUBTEXT1, TEXT},
    ui::{CONTROL_RADIUS, SMALL_SIZE},
};

const CORE_COLUMNS: usize = 16;
const CORE_GAP: f32 = 3.0;

pub(super) fn meter(view: Meter) -> Node {
    match view.shape {
        Shape::Bar => bar_meter(view),
        Shape::Ring => ring_meter(view),
        Shape::History { .. } => history_meter(view),
    }
}

pub(super) fn meters_row(columns: usize, meters: Vec<Meter>) -> Node {
    if meters
        .iter()
        .all(|meter| matches!(meter.shape, Shape::Ring))
    {
        return div()
            .wrap()
            .gap_y(10.0)
            .children(meters.into_iter().map(ring_meter));
    }
    let columns = columns.max(1);
    let mut cells = meters.into_iter().peekable();
    let mut rows = Vec::new();
    while cells.peek().is_some() {
        let row: Vec<Node> = (0..columns)
            .map(|_| match cells.next() {
                Some(next) => div().flex_1().min_w(0.0).child(meter(next)),
                None => div().flex_1(),
            })
            .collect();
        rows.push(div().flex().gap(18.0).children(row));
    }
    div().col().gap(12.0).children(rows)
}

fn bar_meter(view: Meter) -> Node {
    const WIDTH: f32 = 360.0;
    const GLYPH: f32 = 22.0;
    const TILE: f32 = 40.0;
    let muted = view.level.is_some_and(|(_, muted)| muted);
    let tint = if muted { OVERLAY2 } else { view.color };
    let tile = view.glyph.clone().map(|path| {
        div()
            .size(TILE)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(tinted(tint, ACCENT_TINT_ALPHA), CONTROL_RADIUS)
            .child(glyph(path, GLYPH, tint))
    });
    let row = match tile {
        Some(tile) => div().w(WIDTH).px(4.0).child(tile),
        None => div().w_full(),
    }
    .flex()
    .items_center()
    .gap(12.0);
    let Some((value, muted)) = view.level else {
        return row.child(
            div()
                .flex_1()
                .min_w(0.0)
                .col()
                .gap(2.0)
                .when(!view.caption.is_empty(), |words| {
                    words.child(
                        div()
                            .text_size(SMALL_SIZE)
                            .color(SUBTEXT1)
                            .child(moving(view.caption.clone())),
                    )
                })
                .child(
                    div()
                        .min_w(0.0)
                        .truncate()
                        .weight(SEMIBOLD)
                        .color(view.color)
                        .child(moving(view.label.clone())),
                ),
        );
    };
    let percent = (value * 100.0).round() as i32;
    let heading = div()
        .flex()
        .items_baseline()
        .gap(8.0)
        .min_w(0.0)
        .when(!view.caption.is_empty(), |line| {
            line.child(
                div()
                    .flex_none()
                    .text_size(SMALL_SIZE)
                    .color(SUBTEXT1)
                    .child(moving(view.caption.clone()).nowrap()),
            )
        })
        .child(
            div()
                .min_w(0.0)
                .truncate()
                .weight(SEMIBOLD)
                .child(moving(view.label.clone())),
        );
    let amount = div()
        .flex_none()
        .weight(SEMIBOLD)
        .color(if muted { OVERLAY2 } else { TEXT })
        .child(
            moving(if muted {
                "Muted".to_owned()
            } else {
                format!("{percent}%")
            })
            .nowrap(),
        );
    row.child(
        div()
            .flex_1()
            .min_w(0.0)
            .col()
            .gap(2.0)
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .gap(12.0)
                    .child(heading)
                    .child(amount),
            )
            .child(slider(Slider {
                thin: false,
                bars: None,
                value: if muted { 0.0 } else { value },
                color: tint,
                signal: None,
                on_change: None,
                label: None,
            })),
    )
}

fn ring_meter(view: Meter) -> Node {
    const RING: f32 = 54.0;
    const RING_GLYPH: f32 = 22.0;
    const RING_W: f32 = 84.0;
    let level = view.level.map_or(0.0, |(level, _)| level.clamp(0.0, 1.0));
    let dial = ring(RING, level, view.color)
        .flex()
        .items_center()
        .justify_center()
        .children(
            view.glyph
                .clone()
                .map(|path| glyph(path, RING_GLYPH, SUBTEXT1)),
        );
    let body = div()
        .w(RING_W)
        .py(6.0)
        .px(4.0)
        .col()
        .items_center()
        .gap(4.0)
        .child(dial)
        .child(
            div()
                .pt(2.0)
                .text_size(13.0)
                .weight(SEMIBOLD)
                .child(moving(format!("{}%", (level * 100.0).round() as i32))),
        )
        .child(
            div()
                .max_w(RING_W - 8.0)
                .truncate()
                .text_size(11.0)
                .color(OVERLAY2)
                .child(moving(view.label)),
        );
    match view.on_click {
        Some(on_click) => body.hover(CONTROL_RADIUS).on_click(on_click),
        None => body,
    }
}

fn history_meter(view: Meter) -> Node {
    const NAME: f32 = 11.5;
    const GLYPH: f32 = 14.0;
    const VALUE: f32 = 20.0;
    const UNIT: f32 = 12.0;
    const HEIGHT: f32 = 24.0;
    let Shape::History {
        amount,
        unit,
        history,
        phase,
    } = view.shape
    else {
        return div();
    };
    let history = history.map(|series| {
        div()
            .h(HEIGHT)
            .mt(4.0)
            .child(node::chart(vec![series], phase).size_full())
    });
    let spaced = !unit.starts_with(['%', '°']);
    div()
        .col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(5.0)
                .text_size(NAME)
                .weight(SEMIBOLD)
                .color(view.color)
                .children(view.glyph.map(|path| glyph(path, GLYPH, view.color)))
                .child(div().min_w(0.0).truncate().child(moving(view.label))),
        )
        .child(
            div()
                .flex()
                .items_baseline()
                .when(spaced, |figure| figure.gap(3.0))
                .leading(1.2)
                .child(
                    div()
                        .text_size(VALUE)
                        .weight(SEMIBOLD)
                        .child(moving(amount).nowrap()),
                )
                .child(
                    div()
                        .text_size(UNIT)
                        .color(SUBTEXT1)
                        .eases(Easing::Beside, 0.0, FILL_SPRING)
                        .child(moving(unit).nowrap()),
                ),
        )
        .children(history)
}

pub(super) fn bar(fraction: f32, tint: u32, mark: Option<f32>) -> Node {
    let node = div()
        .flex_1()
        .min_w(0.0)
        .h(5.0)
        .clip()
        .bg(track(), PILL)
        .child(
            div()
                .h_full()
                .springy(fraction.clamp(0.0, 1.0))
                .bg(color(tint), PILL),
        );
    match mark {
        Some(mark) => div().flex_1().min_w(0.0).h(5.0).child(node.w_full()).child(
            div()
                .absolute()
                .top(-3.0)
                .left_share(mark.clamp(0.0, 1.0))
                .eases(Easing::Along, mark.clamp(0.0, 1.0), CONTENT_IN)
                .ml(-1.0)
                .w(2.0)
                .h(11.0)
                .bg(color(TEXT), PILL),
        ),
        None => node,
    }
}

pub(super) fn cores(loads: Vec<f32>, tint: u32) -> Node {
    let inner = card::Size::Small.width() - 2.0 * PAD;
    let cell = (inner - CORE_GAP * (CORE_COLUMNS - 1) as f32) / CORE_COLUMNS as f32;
    div()
        .wrap()
        .gap(CORE_GAP)
        .children(loads.into_iter().map(move |load| {
            div()
                .w(cell)
                .h(8.0)
                .bg(color(tint), 2.5)
                .opacity(0.15 + load.clamp(0.0, 1.0) * 0.85)
        }))
}

pub(super) fn legend(items: Vec<(Option<u32>, SharedString)>) -> Node {
    div()
        .flex()
        .gap(12.0)
        .text_size(CAPTION)
        .weight(SEMIBOLD)
        .color(SUBTEXT1)
        .children(items.into_iter().map(|(dot, words)| {
            div()
                .flex()
                .items_center()
                .gap(5.0)
                .nowrap()
                .when(dot.is_some(), |item| item.color(TEXT))
                .children(dot.map(|tint| div().size(7.0).flex_none().bg(color(tint), PILL)))
                .child(text(words))
        }))
}
