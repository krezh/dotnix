//! Molt's bar widget: incoming changes in the bar, and while a build or switch runs, or until its
//! end is seen, a droplet of its own split off the bar with a ring of how far it has come.

use std::{f32::consts::PI, time::Instant};

use molt_core::{
    build::present::{self as build_present, StepState},
    report::present as review_present,
};

use super::{format::IslandUnits, runtime::Molt, state::Updates};
use crate::{
    bar_widget::{BarWidget, Part},
    drawing::{Drawing, Shape},
    features::{Surface, WidgetCx},
    math::color,
    theme::{ACCENT, CRITICAL, GREEN, SUBTEXT1, SURFACE1},
};

/// One step's bar in the droplet's strip.
const STEP_W: f32 = 22.0;
const STEP_H: f32 = 5.0;
const STEP_GAP: f32 = 3.0;
/// Points round each rounded end.
const END_POINTS: usize = 6;

/// A bar `width` long with round ends, its left end at `left`, centred on `middle`.
fn capsule(left: f32, middle: f32, width: f32) -> Vec<(f32, f32)> {
    let radius = (STEP_H / 2.0).min(width / 2.0);
    let (start, end) = (left + radius, left + width - radius);
    let mut points = Vec::with_capacity(2 * (END_POINTS + 1));
    for point in 0..=END_POINTS {
        let angle = PI / 2.0 + PI * point as f32 / END_POINTS as f32;
        points.push((start + radius * angle.cos(), middle - radius * angle.sin()));
    }
    for point in 0..=END_POINTS {
        let angle = -PI / 2.0 + PI * point as f32 / END_POINTS as f32;
        points.push((end + radius * angle.cos(), middle - radius * angle.sin()));
    }
    points
}

/// The build's steps in small: a bar each, green when reached, red where it failed, and the
/// one under way filling.
fn strip(steps: &[(StepState, f32)]) -> Drawing {
    let count = steps.len() as f32;
    let side = count * STEP_W + (count - 1.0).max(0.0) * STEP_GAP;
    let middle = side / 2.0;
    let mut shapes = Vec::new();
    for (index, (state, fill)) in steps.iter().enumerate() {
        let left = index as f32 * (STEP_W + STEP_GAP);
        let (tint, share) = match state {
            StepState::Done => (GREEN, 1.0),
            StepState::Failed => (CRITICAL, 1.0),
            StepState::Now => (ACCENT, fill.clamp(0.0, 1.0)),
            StepState::Waiting | StepState::Skipped => (SURFACE1, 0.0),
        };
        if share < 1.0 {
            shapes.push(Shape::Fill {
                points: capsule(left, middle, STEP_W),
                color: color(SURFACE1),
            });
        }
        if share * STEP_W >= 1.0 {
            shapes.push(Shape::Fill {
                points: capsule(left, middle, STEP_W * share),
                color: color(tint),
            });
        }
    }
    Drawing { side, shapes }
}

/// What the droplet shows, when it shows: a switch first, then the build.
fn mini(state: &Updates, now: Instant) -> Option<build_present::Mini> {
    if let Some(review) = state.switch_shown() {
        return review_present::mini(review, now);
    }
    Some(build_present::mini(state.build_shown()?, now, &IslandUnits))
}

/// The steps in small, saying in its tooltip what they are at.
fn droplet(shown: build_present::Mini, w: &WidgetCx<'_>) -> BarWidget {
    w.compact()
        .tip(format!("{} · {}", shown.title, shown.note))
        .part(Part::Drawing(strip(&shown.steps)))
        .on_click(w.on_island::<Molt>(|molt, _, ui| {
            molt.seen();
            ui.toggle(Molt::panel_handle());
        }))
        .start()
        .droplet()
}

/// With no incoming changes, the ready watched pull requests show in green, since an update now
/// brings their fixes.
pub(super) fn widget(state: &Updates, w: &WidgetCx<'_>) -> Option<BarWidget> {
    if let Some(shown) = mini(state, Instant::now()) {
        return Some(droplet(shown, w));
    }
    let (text, color) = match (&state.error, state.incoming(), state.ready()) {
        (Some(_), _, _) => ("!".to_owned(), CRITICAL),
        (None, 0, ready) if ready > 0 => (ready.to_string(), GREEN),
        (None, incoming, _) if state.report.is_some() => (incoming.to_string(), ACCENT),
        _ => (String::new(), SUBTEXT1),
    };
    let tip = match (&state.error, &state.report) {
        (Some(error), _) => format!("cannot check for updates: {error}"),
        (None, Some(_)) => state.summary(),
        (None, None) => "Molt".to_owned(),
    };
    Some(
        w.compact()
            .color(color)
            .tip(tip)
            .glyph(w.glyph("molt"), color)
            .part(Part::count(text))
            .part(Part::Busy(state.refreshing))
            .on_click(w.toggle(Molt::panel_handle()))
            .on_right(w.call(Molt::refresh)),
    )
}
