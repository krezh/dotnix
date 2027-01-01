use super::{
    sizes::{BADGE_RADIUS, CAPTION, FLAG, PILL},
    surface::track,
};
use crate::{
    components::{
        badge::Mark,
        keycap::{Keycap, Keys},
    },
    gpu::{
        node::{self, BOLD, Node, Rest, SEMIBOLD, div, glyph, moving, text},
        panel::Easing,
        renderer::Sprite,
        widget::tinted,
    },
    math::color,
    panel::{Chip, SharedString},
    stage::CONTENT_IN,
    theme::{ACCENT, ON_ACCENT, OVERLAY1, SUBTEXT1, TEXT},
    ui::{CONTROL_H, CONTROL_RADIUS, HEADING_SIZE},
};

const TAG_ALPHA: u8 = 0x29;
const TAG_H: f32 = 22.0;
const TAG_GLYPH: f32 = 14.0;
const CAP_H: f32 = 24.0;
const CAP_PAD: f32 = 7.0;
const CAP_GAP: f32 = 4.0;
const CAP_GLYPH: f32 = 13.0;
const LARGE_CAP_H: f32 = 44.0;
const LARGE_CAP_PAD: f32 = 14.0;
const LARGE_CAP_GAP: f32 = 8.0;
const LARGE_CAP_GLYPH: f32 = 20.0;

pub fn mark(mark: &Mark, size: f32, fill: f32, key: &str) -> Node {
    let picture = (size * fill).round();
    match mark {
        Mark::Glyph(path, tint) => glyph(path.clone(), (size * 0.56).round(), *tint),
        Mark::Image(path) => node::picture(crate::picture::Picture::File(path.clone()), picture),
        Mark::Picture(source, true) => node::picture(source.clone(), picture)
            .cover()
            .rounded(CONTROL_RADIUS),
        Mark::Picture(source, false) => node::picture(source.clone(), picture),
        Mark::Letter(name, tint) | Mark::Key(name, tint) => div()
            .size(picture)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(color(*tint), CONTROL_RADIUS)
            .text_size((picture * 0.45).round())
            .weight(SEMIBOLD)
            .color(ON_ACCENT)
            .child(text(
                name.chars()
                    .next()
                    .map(|first| match mark {
                        Mark::Key(..) => first.to_string(),
                        _ => first.to_uppercase().to_string(),
                    })
                    .unwrap_or_default(),
            )),
        Mark::Choice { picked, many, .. } => choice(*picked, *many, (picture * 0.9).round()),
        Mark::Drawn(draw) => node::drawing(format!("{key}-mark"), draw(size)),
        Mark::Ring {
            fraction,
            color: tint,
            value,
            ..
        } => ring(size, *fraction, *tint)
            .flex()
            .col()
            .items_center()
            .justify_center()
            .child(
                div()
                    .text_size(18.0)
                    .weight(SEMIBOLD)
                    .leading(1.15)
                    .child(moving(value.clone())),
            ),
        Mark::Marked(inner, path, tint, share) => {
            let disc = (size * share).round();
            let hang = -(size * 0.14).round();
            div()
                .size(size)
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(self::mark(inner, size, fill, key))
                .child(
                    div()
                        .absolute()
                        .right(hang)
                        .bottom(hang)
                        .size(disc + 4.0)
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(color(crate::theme::SURFACE), PILL)
                        .child(glyph(path.clone(), (disc * 0.66).round(), *tint)),
                )
        }
        Mark::Pulsing(inner) => self::mark(inner, size, fill, key).pulsing(),
    }
}

pub(super) fn choice(picked: bool, many: bool, side: f32) -> Node {
    let radius = if many { BADGE_RADIUS } else { PILL };
    let lit = f32::from(u8::from(picked));
    div()
        .size(side)
        .flex_none()
        .child(
            div()
                .absolute()
                .inset(0.0)
                .outline(tinted(OVERLAY1, 0xb3), radius)
                .eases(Easing::Strength, 1.0 - lit, CONTENT_IN),
        )
        .child(
            div()
                .absolute()
                .inset(0.0)
                .flex()
                .items_center()
                .justify_center()
                .bg(color(ACCENT), radius)
                .child(if many {
                    text("✓").color(ON_ACCENT).text_size(side * 0.7)
                } else {
                    div().size(side * 0.4).bg(color(ON_ACCENT), PILL)
                })
                .eases(Easing::Strength, lit, CONTENT_IN),
        )
}

/// Filled from the top, clockwise, with the middle left for what it holds.
pub fn ring(side: f32, fraction: f32, tint: u32) -> Node {
    const STROKE: f32 = 7.0;
    let fraction = fraction.clamp(0.0, 1.0);
    let whole = [0.0, 0.0, side, side];
    div()
        .size(side)
        .flex_none()
        .child(
            node::sprites(vec![Sprite::arc(whole, STROKE, 0.0, 1.0, track())])
                .absolute()
                .left(0.0)
                .top(0.0),
        )
        .child(
            node::sprites(vec![Sprite::arc(whole, STROKE, 0.0, fraction, color(tint))])
                .absolute()
                .left(0.0)
                .top(0.0)
                .eases(Easing::Arc, fraction, CONTENT_IN),
        )
}

/// With room kept past its corner, so a badge coming and going moves nothing.
pub(super) fn badged(target: Node, badge: Option<SharedString>) -> Node {
    const OVERHANG: f32 = crate::components::button::BADGE_OVERHANG;
    const SIDE: f32 = 17.0;
    const RING: f32 = 2.0;
    div()
        .flex_none()
        .pt(OVERHANG)
        .pr(OVERHANG)
        .child(target)
        .when_some(badge, |holder, words| {
            holder.child(
                div()
                    .absolute()
                    .top(0.0)
                    .right(0.0)
                    .flex()
                    .min_w(SIDE)
                    .h(SIDE)
                    .p(RING)
                    .bg(color(crate::theme::BASE), BADGE_RADIUS)
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .px(4.0)
                            .text_size(10.5)
                            .weight(BOLD)
                            .color(ON_ACCENT)
                            .bg(color(ACCENT), BADGE_RADIUS - RING)
                            .child(moving(words)),
                    ),
            )
        })
}

/// Small glyphs after a name, such as how a keybind behaves.
pub(super) fn flags(flags: Vec<(std::path::PathBuf, u32)>) -> Node {
    div().flex_none().flex().items_center().gap(4.0).children(
        flags
            .into_iter()
            .map(|(path, tint)| glyph(path, FLAG, tint)),
    )
}

/// Keys as raised caps side by side, at a row's size or large.
pub(super) fn keycaps(keys: Keys, large: bool) -> Node {
    let (height, pad, gap, size, mark, radius) = if large {
        (
            LARGE_CAP_H,
            LARGE_CAP_PAD,
            LARGE_CAP_GAP,
            HEADING_SIZE,
            LARGE_CAP_GLYPH,
            CONTROL_RADIUS,
        )
    } else {
        (CAP_H, CAP_PAD, CAP_GAP, CAPTION, CAP_GLYPH, BADGE_RADIUS)
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(gap)
        .children(keys.into_iter().map(|cap| {
            let raised = div()
                .flex_none()
                .h(height)
                .min_w(height)
                .px(pad)
                .flex()
                .items_center()
                .justify_center()
                .gap(CAP_GAP)
                .rest(Rest::Raised, radius)
                .text_size(size)
                .weight(SEMIBOLD);
            match cap {
                Keycap::Held(words) => raised.color(SUBTEXT1).child(text(words).nowrap()),
                Keycap::Key(words) => raised.color(TEXT).child(text(words).nowrap()),
                Keycap::Glyph(path, name) => raised.child(glyph(path, mark, TEXT)).tip_name(name),
                Keycap::Labelled(path, words) => raised
                    .color(TEXT)
                    .child(glyph(path, mark, TEXT))
                    .child(text(words).nowrap()),
                Keycap::Through => div()
                    .flex_none()
                    .text_size(size)
                    .color(OVERLAY1)
                    .child(text("…")),
            }
        }))
}

pub(in crate::gpu) fn chip(chip: Chip) -> Node {
    if chip.wide {
        return div()
            .w_full()
            .h(CONTROL_H)
            .flex()
            .items_center()
            .justify_center()
            .bg(tinted(chip.color, TAG_ALPHA), CONTROL_RADIUS)
            .text_size(CAPTION)
            .weight(BOLD)
            .color(chip.color)
            .child(moving(chip.label).nowrap())
            .when(chip.busy, |node| node.beams(true));
    }
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(5.0)
        .h(TAG_H)
        .pl(if chip.glyph.is_some() { 6.0 } else { 8.0 })
        .pr(8.0)
        .bg(tinted(chip.color, TAG_ALPHA), BADGE_RADIUS)
        .text_size(CAPTION)
        .weight(SEMIBOLD)
        .color(chip.color)
        .children(chip.glyph.map(|path| glyph(path, TAG_GLYPH, chip.color)))
        .child(text(chip.label).nowrap())
        .when(chip.busy, |node| node.beams(true))
}
