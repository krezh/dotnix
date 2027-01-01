//! A droplet split off the bar while something downloads or waits paused: a ring of how far all of
//! it has come, and the same in figures.

use super::{
    runtime::Downloads,
    state::{Overall, State},
};
use crate::{
    bar_widget::{BarWidget, Emphasis, Part},
    drawing::{Drawing, Shape, arc},
    features::{Surface, WidgetCx},
    math::color,
    theme::{ACCENT, OVERLAY1, SURFACE1},
    tooltip::{Row, Tooltip},
};

/// The ring's size, as a glyph's, and how thick it is.
const RING: f32 = 20.0;
const RING_W: f32 = 3.0;
/// The most the tooltip lists.
const LISTED: usize = 4;

fn ring(overall: &Overall) -> Drawing {
    let stroke = |to: f32, tint: u32| Shape::Stroke {
        points: arc(RING, RING_W, 0.0, to),
        width: RING_W,
        color: color(tint),
    };
    let mut shapes = vec![stroke(1.0, SURFACE1)];
    let tint = if overall.running { ACCENT } else { OVERLAY1 };
    if let Some(fraction) = overall.fraction().filter(|fraction| *fraction > 0.0) {
        shapes.push(stroke(fraction, tint));
    }
    Drawing { side: RING, shapes }
}

fn tip(state: &State, overall: &Overall, w: &WidgetCx<'_>) -> Tooltip {
    let tint = if overall.running { ACCENT } else { OVERLAY1 };
    let rows = state
        .downloads
        .iter()
        .filter(|download| download.is_under_way())
        .take(LISTED)
        .map(|download| {
            Row::new(
                format!("{}%", (download.fraction() * 100.0) as u32),
                if download.is_running() {
                    ACCENT
                } else {
                    OVERLAY1
                },
                download.name.clone(),
            )
        });
    Tooltip::named("Downloads")
        .glyph(w.glyph("download"), tint)
        .pill(state.summary(), tint)
        .rows(rows)
}

pub(super) fn widget(state: &State, w: &WidgetCx<'_>) -> Option<BarWidget> {
    if !state.is_under_way() {
        return None;
    }
    let overall = state.overall();
    Some(
        w.compact()
            .tooltip(tip(state, &overall, w))
            .part(Part::Drawing(ring(&overall)))
            .part(Part::text(overall.words(), Emphasis::Label))
            .rests_as(Part::Drawing(ring(&overall)))
            .says((state.running(), overall.running))
            .on_click(w.toggle(Downloads::panel_handle()))
            .start()
            .droplet(),
    )
}

#[cfg(test)]
#[path = "widget_test.rs"]
mod tests;
