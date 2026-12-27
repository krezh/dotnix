use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use super::state::{Growing, Island, Tip};
use crate::{
    components::{
        marquee::{BRISK, TICK},
        measure::Measure,
    },
    features::AnyLocal,
    gpu::{glass::Glass, menu::Menu, paint::Painter, panel::MorphText},
    spring::Spring,
    stage::Mode,
};

impl Island {
    /// `pace` as a whole number of the monitor's frames, so frames drawn at it keep the same place
    /// between the monitor's refreshes instead of drifting across them.
    pub(super) fn on_beat(&self, pace: Duration) -> Duration {
        let frames = (pace.as_secs_f64() / self.frame_time.as_secs_f64())
            .round()
            .max(1.0);
        self.frame_time.mul_f64(frames)
    }

    #[tracing::instrument(level = "trace", skip_all)]
    pub(super) fn measure_locals(&mut self, painter: &mut Painter) {
        let painter = std::cell::RefCell::new(painter);
        let lines = |text: &str, size: f32, width: f32| {
            painter
                .borrow_mut()
                .wrapped_count(crate::theme::FONT, text, size, width)
        };
        let changed: Vec<&'static str> = self
            .stage
            .locals
            .iter_mut()
            .filter_map(|(name, local)| local.measure(&Measure::new(&lines)).then_some(*name))
            .collect();
        for name in changed {
            self.local_changed(name);
        }
    }

    pub(super) fn still(&self, local_still: impl Fn(&dyn AnyLocal) -> bool) -> bool {
        self.stage.still(local_still)
            && self.stand.is_settled()
            && self.strip.is_settled()
            && self.wheels.is_empty()
            && self.menu.as_ref().is_none_or(Menu::is_settled)
            && self.bubble.is_settled()
            && self.flight.is_none()
            && self.carry.is_settled()
            && self
                .eases
                .values()
                .flat_map(HashMap::values)
                .all(Spring::is_settled)
            && self.grips.values().all(Spring::is_settled)
            && self.panel_glass.values().all(Glass::is_settled)
            && self.bar_glass.is_settled()
            && self.chrome_glass.is_settled()
            && self
                .overs
                .values()
                .all(|over| over.pull == 0.0 && over.stretch.is_settled())
            && self.growing.values().all(Growing::is_settled)
            && self.stretch.is_settled()
            && self
                .rises
                .values()
                .flat_map(HashMap::values)
                .all(Spring::is_settled)
            && !self
                .built
                .values()
                .any(|built| built.morphs.iter().any(MorphText::is_running))
            && !self
                .cache
                .values()
                .any(|cached| cached.drawn.morphs.iter().any(MorphText::is_running))
    }

    pub(super) fn feature_pace(&self) -> Option<Duration> {
        if self.still(|local| local.is_settled() || local.is_drifting()) {
            Some(TICK)
        } else {
            self.still(|local| local.is_settled() || local.is_drifting() || local.is_brisk())
                .then_some(BRISK)
        }
    }

    /// Redraws the widgets of features still moving, whose locals only they know the look of.
    /// Only as often as the slowest pace their motion allows, so a frame drawn sooner for
    /// something else, such as a beam, moves just that.
    #[tracing::instrument(level = "trace", skip_all)]
    pub(super) fn forget_unsettled(&mut self) {
        let moving: Vec<&'static str> = self
            .stage
            .locals
            .iter()
            .filter(|(_, local)| !local.is_settled())
            .map(|(name, _)| *name)
            .collect();
        let pace = self
            .stage
            .locals
            .iter()
            .filter(|(_, local)| !local.is_settled())
            .map(|(_, local)| {
                if local.is_drifting() {
                    Some(TICK)
                } else if local.is_brisk() {
                    Some(BRISK)
                } else {
                    None
                }
            })
            .try_fold(TICK, |slowest, pace| pace.map(|pace| slowest.min(pace)));
        if !moving.is_empty()
            && let Some(pace) = pace
            && self.shown_at + self.frame_time / 2 < self.moved_at + self.on_beat(pace)
        {
            return;
        }
        self.moved_at = self.shown_at;
        let settling = std::mem::replace(&mut self.moving, moving.clone());
        let names = moving.into_iter().chain(settling);
        for name in names {
            self.note_change(name);
            self.forget_widgets_of(name);
        }
    }

    pub fn next_wake(&self) -> Option<Instant> {
        let hidden = self.stage.hidden();
        let widgets = self
            .cache
            .values()
            .filter(|_| !hidden)
            .filter_map(|cached| cached.redraw_at);
        let tip = self.tip.as_ref().and_then(Tip::due);
        let waiting = !self.turn.ready() || !self.has_surface();
        let pace = self
            .pace
            .filter(|_| !waiting)
            .map(|pace| self.drew_at + pace);
        let refresh = self
            .refresh
            .filter(|_| !waiting)
            .map(|every| self.refreshed + self.on_beat(every));
        widgets
            .chain(tip)
            .chain(pace)
            .chain(refresh)
            .chain(self.leave_at)
            .chain(self.reach_until)
            .chain(self.menu_leave_at)
            .chain(self.redraw_at)
            .chain(self.turn.again())
            .chain(self.stage.next_due())
            .chain(self.warm_at())
            .min()
    }

    /// Whatever has come due: a feature's time, or a widget that moves.
    #[tracing::instrument(level = "trace", skip_all)]
    pub fn tick(&mut self, now: Instant) {
        if self.sunk && !self.stage.sunk() {
            self.turn.unseen();
        }
        if self.turn.elapse(now) {
            tracing::trace!(target: "island::frames", reason = "turn", "tick dirty");
            self.dirty = true;
        }
        if self.leave_at.is_some_and(|at| at <= now) {
            self.leave_at = None;
            self.set_mode(Mode::Collapsed);
        }
        if self.menu_leave_at.is_some_and(|at| at <= now) {
            self.close_menu();
        }
        if self.reach_until.is_some_and(|at| at <= now) {
            self.reach_until = None;
            self.dirty = true;
        }
        if self.redraw_at.is_some_and(|at| at <= now) {
            self.redraw_at = None;
            self.stale = true;
            tracing::trace!(target: "island::frames", reason = "redraw_at", "tick dirty");
            self.dirty = true;
        }
        for name in self.stage.elapse(now) {
            self.local_changed(name);
        }
        if !self.stage.hidden() {
            let before = self.cache.len();
            self.cache.retain(|kind, cached| {
                let due = cached.redraw_at.is_some_and(|at| at <= now);
                if due {
                    tracing::trace!(
                        target: "island::frames",
                        widget = kind.0,
                        moving = cached.moving,
                        "widget due"
                    );
                }
                !due
            });
            if self.cache.len() != before {
                tracing::trace!(target: "island::frames", reason = "widget due", "tick dirty");
                self.dirty = true;
            }
        }
        if self.pace.is_some_and(|pace| self.drew_at + pace <= now) {
            tracing::trace!(target: "island::frames", reason = "pace", "tick dirty");
            self.dirty = true;
        }
        if self
            .refresh
            .is_some_and(|every| self.refreshed + self.on_beat(every) <= now)
        {
            self.stale = true;
            self.dirty = true;
        }
        if let Some(tip) = &mut self.tip
            && tip.due().is_some_and(|due| due <= now)
        {
            tip.shown = true;
            tip.behind = false;
            self.dirty = true;
        }
    }
}
