use super::sizes::{ROW_RADIUS, SEARCH_ICON, WASH_ALPHA};
use crate::{
    gpu::{
        depth::{self, Depth},
        node::{Node, Rest, div, glyph},
        panel::Easing,
        widget::{color_alpha, tinted},
    },
    math::color,
    stage::CONTENT_IN,
    theme::{
        ACCENT, ACCENT_TINT_ALPHA, CONTROL_ALPHA, CRUST, POPOVER_OPACITY, RED, SURFACE,
        SURFACE_BORDER_ALPHA, SURFACE1, TINT, TRACK_ALPHA, with_alpha,
    },
    ui::{CONTROL_RADIUS, PANEL_RADIUS, STRIP_PAD},
};

/// Under a strip pill's glass, so the sunken track does not show through it.
pub(in crate::gpu) const PILL_BASE_ALPHA: u8 = 0xb8;
const WASHED_GLYPH: f32 = 18.0;

/// How what opens a surface looks at rest: its fill and border, or none for raised glass, its
/// corners and its depth.
pub type Look = (Option<([f32; 4], [f32; 4])>, f32, Option<Depth>);

pub(in crate::gpu) fn surface_fill(active: bool) -> [f32; 4] {
    color_alpha(if active {
        with_alpha(ACCENT, ACCENT_TINT_ALPHA)
    } else {
        with_alpha(SURFACE1, CONTROL_ALPHA)
    })
}

pub(super) fn track() -> [f32; 4] {
    tinted(TINT, TRACK_ALPHA / 2)
}

pub(super) fn hairline() -> [f32; 4] {
    tinted(SURFACE1, 0x59)
}

/// A clickable surface, centring what it holds.
pub(in crate::gpu) fn control(rest: Option<Rest>, radius: f32) -> Node {
    let node = div().flex().items_center().justify_center().hover(radius);
    match rest {
        Some(rest) => node.rest(rest, radius),
        None => node,
    }
}

/// What a control rests on: raised glass, lit in the accent while `active`.
pub(in crate::gpu) fn resting(active: bool) -> Rest {
    if active {
        Rest::Lit(ACCENT)
    } else {
        Rest::Raised
    }
}

/// A popover's own surface, nearly solid over what is under it.
pub(in crate::gpu) fn card_fill(radius: f32) -> Node {
    div()
        .bg(
            color(SURFACE).map(|channel| channel * POPOVER_OPACITY),
            radius,
        )
        .outline(tinted(SURFACE1, SURFACE_BORDER_ALPHA), radius)
}

pub(in crate::gpu) fn card_surface() -> Node {
    div().card(PANEL_RADIUS)
}

pub(super) fn raised_pill() -> Depth {
    Depth::Raised(tinted(SURFACE1, PILL_BASE_ALPHA))
}

pub(super) fn strip_surface(node: Node) -> Node {
    let radius = ROW_RADIUS + STRIP_PAD;
    node.bg(tinted(CRUST, depth::TRACK_ALPHA), radius)
        .depth(Depth::Sunken, radius)
}

/// How strong a field's edge is while it is typed in.
const FOCUSED_EDGE: f32 = 0.6;
/// The same while what it holds is wrong, and once it is typed in as well.
const WRONG_EDGE: f32 = 0.8;
const WRONG_FOCUSED_EDGE: f32 = 1.0;

/// How strong a field's accent and red edges are. What is wrong shows over where typing goes.
fn edges(focused: bool, wrong: bool) -> (f32, f32) {
    match (focused, wrong) {
        (false, false) => (0.0, 0.0),
        (true, false) => (FOCUSED_EDGE, 0.0),
        (false, true) => (0.0, WRONG_EDGE),
        (true, true) => (0.0, WRONG_FOCUSED_EDGE),
    }
}

const FIELD_ALPHA: u8 = 0x6b;

/// What a field to type in is sunk into its card with.
pub(super) fn sunk(node: Node) -> Node {
    node.bg(tinted(CRUST, FIELD_ALPHA), CONTROL_RADIUS)
        .depth(Depth::Sunken, CONTROL_RADIUS)
}

/// A field's accent and red edges, which the caller lays over it.
pub(super) fn field_edges(focused: bool, wrong: bool) -> [Node; 2] {
    let edge = |tint, strength| {
        div().inert().outline(color(tint), CONTROL_RADIUS).eases(
            Easing::Strength,
            strength,
            CONTENT_IN,
        )
    };
    let (lit, red) = edges(focused, wrong);
    [edge(ACCENT, lit), edge(RED, red)]
}

/// A field to type in: sunk, its edge lit while `focused` and red while `wrong`.
pub(super) fn field(focused: bool, wrong: bool) -> Node {
    sunk(div())
        .types(CONTROL_RADIUS)
        .children(field_edges(focused, wrong).map(|edge| edge.absolute().inset(0.0)))
}

/// How a collapsed field looks at rest, `lit` while it holds something: its fill and border, its
/// corners and its depth.
pub fn field_look(lit: bool, wrong: bool) -> Look {
    let sunken = tinted(CRUST, FIELD_ALPHA);
    let fill = if lit {
        let over = tinted(ACCENT, ACCENT_TINT_ALPHA);
        std::array::from_fn(|at| over[at] + sunken[at] * (1.0 - over[3]))
    } else {
        sunken
    };
    let (_, red) = edges(false, wrong);
    (
        Some((fill, color(RED).map(|channel| channel * red))),
        CONTROL_RADIUS,
        Some(Depth::Sunken),
    )
}

/// A glyph in its color on a square washed in it.
pub(super) fn washed(path: std::path::PathBuf, tint: u32) -> Node {
    div()
        .size(SEARCH_ICON)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .bg(tinted(tint, WASH_ALPHA), ROW_RADIUS)
        .child(glyph(path, WASHED_GLYPH, tint))
}

#[cfg(test)]
#[path = "surface_test.rs"]
mod tests;
