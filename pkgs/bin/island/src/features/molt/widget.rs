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
    drawing::{Drawing, Shape, arc},
    features::{Surface, WidgetCx},
    math::color,
    theme::{ACCENT, CRITICAL, GREEN, PEACH, SUBTEXT1, SURFACE1},
    time,
    tooltip::{Row, Tooltip},
    units,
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

/// The ring's size, as a glyph's, and how thick it is.
const RING: f32 = 20.0;
const RING_W: f32 = 3.0;
/// Between two steps' arcs, along the ring.
const RING_GAP: f32 = 2.5;

/// The strip wound into a ring, to rest as over a fullscreen window: an arc each, green when
/// reached, red where it failed, and the one under way filling.
fn ring(steps: &[(StepState, f32)]) -> Drawing {
    let count = steps.len().max(1) as f32;
    let radius = (RING - RING_W) / 2.0;
    // The gap in turns, and the round ends reaching into it.
    let gap = (RING_GAP + RING_W) / (2.0 * PI * radius);
    let span = (1.0 / count - gap).max(0.01);
    let mut shapes = Vec::new();
    for (index, (state, fill)) in steps.iter().enumerate() {
        let from = index as f32 / count + gap / 2.0;
        let (tint, share) = match state {
            StepState::Done => (GREEN, 1.0),
            StepState::Failed => (CRITICAL, 1.0),
            StepState::Now => (ACCENT, fill.clamp(0.0, 1.0)),
            StepState::Waiting | StepState::Skipped => (SURFACE1, 0.0),
        };
        if share < 1.0 {
            shapes.push(Shape::Stroke {
                points: arc(RING, RING_W, from, from + span),
                width: RING_W,
                color: color(SURFACE1),
            });
        }
        if share > 0.0 {
            shapes.push(Shape::Stroke {
                points: arc(RING, RING_W, from, from + span * share),
                width: RING_W,
                color: color(tint),
            });
        }
    }
    Drawing { side: RING, shapes }
}

/// How far the steps have come, for a droplet resting over a fullscreen window to open again at
/// each new step, but not as one fills.
fn reached(steps: &[(StepState, f32)]) -> (usize, bool) {
    let done = steps
        .iter()
        .filter(|(state, _)| matches!(state, StepState::Done))
        .count();
    let failed = steps
        .iter()
        .any(|(state, _)| matches!(state, StepState::Failed));
    (done, failed)
}

/// What the droplet shows, when it shows: a switch first, then the build.
fn mini(state: &Updates, now: Instant) -> Option<build_present::Mini> {
    if let Some(review) = state.switch_shown() {
        return review_present::mini(review, now);
    }
    Some(build_present::mini(state.build_shown()?, now, &IslandUnits))
}

fn build_tip(shown: &build_present::Mini) -> Tooltip {
    let color = if shown.failed {
        CRITICAL
    } else if shown.ready {
        GREEN
    } else {
        ACCENT
    };
    let took = units::running(shown.elapsed.as_secs());
    let row = if shown.note.is_empty() {
        Row::new(shown.step, color, took)
    } else {
        Row::new(shown.step, color, shown.note.clone()).figure(took, color)
    };
    let tip = Tooltip::named(shown.title.clone()).row(row);
    let current = shown
        .steps
        .iter()
        .position(|(state, _)| matches!(state, StepState::Now | StepState::Failed));
    match current {
        Some(index) => tip.pill(format!("{} of {}", index + 1, shown.steps.len()), color),
        None => tip,
    }
}

/// Ready pull requests, and apart from them the newest changes to come.
fn updates_tip(state: &Updates) -> Tooltip {
    if let Some(error) = &state.error {
        return Tooltip::fact(
            Row::new("Molt", CRITICAL, error.clone()).pill("Cannot check", CRITICAL),
        );
    }
    let mut tip = Tooltip::named("Molt");
    let Some(report) = &state.report else {
        return if state.checking {
            tip.pill("Checking…", ACCENT)
        } else {
            tip
        };
    };
    let (ready, incoming) = (state.ready(), state.incoming());
    if ready > 0 {
        tip = tip.pill(format!("{ready} ready"), GREEN);
    }
    if incoming > 0 {
        tip = tip.pill(format!("{incoming} incoming"), ACCENT);
    }
    if ready == 0 && incoming == 0 {
        tip = tip.pill("Up to date", GREEN);
    }
    let now = time::now();
    let prs = report
        .watchlist
        .iter()
        .flat_map(|list| &list.prs)
        .filter(|pr| pr.ready)
        .take(2)
        .map(|pr| {
            let repo = pr.repo.rsplit('/').next().unwrap_or_default();
            Row::new(format!("#{}", pr.pr_number), GREEN, pr.title.clone())
                .figure(repo.to_owned(), GREEN)
        });
    let commits = report.commits.iter().take(3).map(|commit| {
        Row::new(
            units::ago(now.saturating_sub(commit.time)),
            ACCENT,
            commit.summary.clone(),
        )
    });
    tip.rows(prs).apart(commits)
}

/// The steps in small, saying in its tooltip what they are at.
fn droplet(shown: build_present::Mini, w: &WidgetCx<'_>) -> BarWidget {
    w.compact()
        .tooltip(build_tip(&shown).glyph(w.glyph("molt"), PEACH))
        .part(Part::Drawing(strip(&shown.steps)))
        .rests_as(Part::Drawing(ring(&shown.steps)))
        .says(reached(&shown.steps))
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
    Some(
        w.compact()
            .color(color)
            .tooltip(updates_tip(state).glyph(
                w.glyph("molt"),
                if state.error.is_some() {
                    CRITICAL
                } else {
                    PEACH
                },
            ))
            .glyph(w.glyph("molt"), color)
            .part(Part::count(text))
            .part(Part::Busy(state.refreshing))
            .on_click(w.toggle(Molt::panel_handle()))
            .on_right(w.call(Molt::refresh)),
    )
}

#[cfg(test)]
#[path = "widget_test.rs"]
mod tests;
