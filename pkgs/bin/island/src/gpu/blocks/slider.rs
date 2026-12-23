use super::sizes::{BADGE_RADIUS, PILL};
use crate::{
    components::{
        segments, slider as slider_fill,
        slider::{Bars, HIT_H, OnChange, Slider, SliderLabel, TRACK_H},
    },
    gpu::{
        node::{MEDIUM, Node, SEMIBOLD, div, glyph, moving, text},
        widget::tinted,
    },
    math::{color, mixed},
    theme::{CRUST, ON_ACCENT, TEXT, TINT, TRACK_ALPHA},
    ui::{CONTROL_RADIUS, SMALL_SIZE},
};

const LARGE_H: f32 = 42.0;
const LARGE_GLYPH: f32 = 20.0;
const LARGE_PAD: f32 = 12.0;
const DIM_ALPHA: u8 = 0x8c;

/// A slider as bars at their levels, lit up to its value, with a line at the value and, while the
/// pointer is over it, a fainter one under the pointer with what it would pick there.
fn bars_slider(value: f32, tint: u32, bars: Bars, on_change: Option<OnChange>) -> Node {
    const BARS_H: f32 = 64.0;
    const BAR_GAP: f32 = 3.0;
    const BAR_MIN: f32 = 4.0;
    const BAR_RADIUS: f32 = 2.0;
    const UNLIT_ALPHA: u8 = 0x29;
    const ALL_ALPHA: u8 = 0x73;
    /// A lit bar fades to this much less of its color at its foot.
    const LIT_FADE: f32 = 0.25;
    const HEAD_W: f32 = 2.0;
    const HEAD_OVER: f32 = 4.0;
    const POINTER_ALPHA: u8 = 0x59;
    const BUBBLE_W: f32 = 44.0;
    const BUBBLE_H: f32 = 18.0;
    const BUBBLE_SIZE: f32 = 12.0;
    const BUBBLE_RISE: f32 = 8.0;
    const BUBBLE_LIFT: f32 = 4.0;
    let count = bars.levels.len().max(1) as f32;
    let unlit = bars.unlit.clamp(0.0, 1.0);
    let row = bars.levels.iter().enumerate().map(|(index, level)| {
        let lit = (index as f32 + 0.5) / count < value;
        let split = if lit {
            color(tint)
        } else {
            tinted(TINT, UNLIT_ALPHA)
        };
        div()
            .flex_1()
            .min_w(0.0)
            .h(BAR_MIN.max(level.clamp(0.0, 1.0) * BARS_H))
            .bg(mixed(split, tinted(tint, ALL_ALPHA), unlit), BAR_RADIUS)
            .when(lit, |bar| bar.fades_down(LIT_FADE * (1.0 - unlit)))
    });
    let reach = BARS_H + 2.0 * HEAD_OVER;
    let line = |share: f32, width: f32, fill: [f32; 4], shown: f32| {
        div()
            .absolute()
            .top(-HEAD_OVER + reach * (1.0 - shown))
            .h(reach * shown)
            .left_share(share)
            .ml(-width / 2.0)
            .w(width)
            .bg(fill, PILL)
    };
    let head = (unlit < 1.0).then(|| line(value, HEAD_W, color(TEXT), 1.0 - unlit));
    let pointer = bars.pointer.map(|(share, words, shown)| {
        let share = share.clamp(0.0, 1.0);
        let shown = shown.clamp(0.0, 1.0) * (1.0 - unlit);
        let bubble = div()
            .absolute()
            .opacity(shown)
            .top(-(HEAD_OVER + BUBBLE_RISE + BUBBLE_H) + BUBBLE_LIFT * (1.0 - shown))
            .left_share(share)
            .ml(-BUBBLE_W / 2.0)
            .w(BUBBLE_W)
            .h(BUBBLE_H)
            .flex()
            .items_center()
            .justify_center()
            .bg(color(TEXT), BADGE_RADIUS)
            .text_size(BUBBLE_SIZE)
            .weight(MEDIUM)
            .color(CRUST)
            .child(text(words).nowrap());
        [
            line(share, 1.0, tinted(TEXT, POINTER_ALPHA), 1.0).opacity(shown),
            bubble,
        ]
    });
    let node = div()
        .w_full()
        .h(BARS_H)
        .flex()
        .items_end()
        .gap(BAR_GAP)
        .children(row)
        .children(pointer.into_iter().flatten())
        .children(head);
    let node = match bars.on_point {
        Some(handler) => node.on_point(handler),
        None => node,
    };
    match on_change {
        Some(on_change) => node.slides(on_change),
        None => node,
    }
}

pub(super) fn slider(view: Slider) -> Node {
    if let Some(bars) = view.bars {
        return bars_slider(view.value.clamp(0.0, 1.0), view.color, bars, view.on_change);
    }
    let value = view.value.clamp(0.0, 1.0);
    let (height, radius) = match view.label {
        Some(_) => (LARGE_H, CONTROL_RADIUS),
        None if view.thin => (slider_fill::THIN_H, PILL),
        None => (TRACK_H, PILL),
    };
    let fill_tint = if view.signal.is_some() {
        tinted(view.color, DIM_ALPHA)
    } else {
        color(view.color)
    };
    let label_row = |inside: &SliderLabel, tint: u32| {
        div()
            .absolute()
            .top(0.0)
            .left(0.0)
            .right(0.0)
            .h(height)
            .flex()
            .items_center()
            .gap(10.0)
            .px(LARGE_PAD)
            .text_size(SMALL_SIZE)
            .weight(SEMIBOLD)
            .color(tint)
            .nowrap()
            .children(
                inside
                    .glyph
                    .clone()
                    .map(|path| glyph(path, LARGE_GLYPH, tint)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(0.0)
                    .truncate()
                    .child(moving(inside.label.clone())),
            )
            .child(div().flex_none().child(moving(inside.amount.clone())))
    };
    let light = view.label.as_ref().map(|inside| label_row(inside, TEXT));
    let dark = view
        .label
        .as_ref()
        .filter(|_| value > 0.0)
        .map(|inside| label_row(inside, ON_ACCENT).w_share(1.0 / value));
    let signal = view
        .signal
        .map(|signal| signal.clamp(0.0, 1.0))
        .filter(|signal| *signal > 0.0)
        .map(|signal| {
            div()
                .absolute()
                .top(0.0)
                .left(0.0)
                .h_full()
                .w_share(signal * value)
                .bg(color(view.color), radius)
        });
    let track = div()
        .w_full()
        .h(height)
        .bg(tinted(TINT, TRACK_ALPHA), radius)
        .children(light)
        .child(
            div()
                .absolute()
                .top(0.0)
                .left(0.0)
                .h_full()
                .springy_with(value, slider_fill::FILL_SPRING)
                .clip()
                .bg(fill_tint, radius)
                .children(dark),
        )
        .children(signal);
    let node = div()
        .w_full()
        .when(view.label.is_none() && !view.thin, |hit| {
            hit.py((HIT_H - TRACK_H) / 2.0)
        })
        .child(track);
    match view.on_change {
        Some(on_change) => node.slides(on_change),
        None => node,
    }
}

pub(super) fn segments_row(level: f32, hold: f32) -> Node {
    const COUNT: usize = 32;
    let half = 0.5 / COUNT as f32;
    div()
        .flex()
        .gap(2.0)
        .h(4.0)
        .children((0..COUNT).map(|index| {
            let at = (index as f32 + 0.5) / COUNT as f32;
            let lit = at <= level || (hold > level && (at - hold).abs() < half);
            let fill = if lit {
                color(segments::color(at))
            } else {
                tinted(TINT, TRACK_ALPHA)
            };
            div().flex_1().h_full().bg(fill, 1.0)
        }))
}
