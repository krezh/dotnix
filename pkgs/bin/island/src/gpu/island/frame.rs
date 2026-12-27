use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use smithay_client_toolkit::{compositor::CompositorState, shell::WaylandSurface};
use tracing::debug;
use wayland_client::Proxy;

use super::state::{Growing, Island};
use crate::{
    components::{
        marquee::{BRISK, TICK},
        overscroll::{LET_GO, REACH},
    },
    config::Widget,
    glyphs::Glyphs,
    gpu::{
        laps::Laps,
        menu::Menu,
        paint::Painter,
        renderer::{Gpu, Presented, Sprite, View, pieces_of},
    },
    spring::rubber,
    stage::{COLLAPSED_LAYER, Mode, Panel, SHAPE_SPRING, collapsed_width},
};

const MAX_STEP: Duration = Duration::from_millis(50);
/// How near the bar's width comes to that of what is on it before it goes with it.
const IN_STEP: f32 = 3.0;
const SLOW_FRAME: Duration = Duration::from_millis(3);
const GAP: Duration = Duration::from_millis(12);

impl Island {
    /// Something needs drawing, and the compositor is ready for it.
    pub fn wants_frame(&self) -> bool {
        self.dirty && self.configured && self.turn.ready() && self.has_surface()
    }

    #[tracing::instrument(level = "trace", skip_all)]
    pub fn frame(
        &mut self,
        glyphs: &Glyphs,
        painter: &mut Painter,
        gpu: &Gpu,
        compositor: &CompositorState,
    ) {
        self.dirty = false;
        self.sync_monitor();
        let now = Instant::now() + self.beat.ahead();
        self.shown_at = now;
        let mut laps = Laps::start();
        let since = self.last_frame.map(|last| now - last);
        if let Some(gap) = since
            && gap > GAP
        {
            debug!(
                target: "island::frames",
                mode = ?self.stage.mode,
                gap = ?gap,
                "frame gap"
            );
        }
        let dt = since
            .map_or(Duration::ZERO, |gap| gap.min(MAX_STEP))
            .as_secs_f32();
        self.stage.advance(dt, now);
        if self.stage.mode == Mode::Open(Panel::Popups) && !self.stage.popup_waiting() {
            self.sync_popups();
        }
        for folded in self.stage.perches.advance(dt, now) {
            self.cache.remove(&Widget(folded));
        }
        self.stand.advance(dt, now);
        if self.look.glow > 0.0 {
            let levels = self
                .stage
                .features
                .iter()
                .find_map(|feature| feature.glow());
            self.aura
                .update(levels.as_deref().unwrap_or_default(), levels.is_some());
        }
        self.aim_grips();
        self.aim_glides();
        self.advance_wheels(dt, now);
        for over in self.overs.values_mut() {
            if over.pull != 0.0 {
                if over.last.is_some_and(|last| now - last < LET_GO) {
                    over.stretch.reset(rubber(over.pull, REACH));
                } else {
                    over.pull = 0.0;
                    over.stretch.retarget(0.0, SHAPE_SPRING);
                }
            }
            over.stretch.advance(dt, now);
        }
        let risen = self.rises.values_mut().flat_map(HashMap::values_mut);
        let eased = self.eases.values_mut().flat_map(HashMap::values_mut);
        let grown = self.growing.values_mut().flat_map(|growing| {
            [
                &mut growing.grown,
                &mut growing.revealed,
                &mut growing.left,
                &mut growing.width,
            ]
        });
        for spring in eased
            .chain(risen)
            .chain(self.grips.values_mut())
            .chain(grown)
        {
            spring.advance(dt, now);
        }
        for glass in self.panel_glass.values_mut() {
            glass.advance(dt, now);
        }
        self.bar_glass.advance(dt, now);
        self.chrome_glass.advance(dt, now);
        for surface in self
            .built
            .values_mut()
            .flat_map(|built| &mut built.surfaces)
        {
            surface.live = self.growing.get(&surface.key).is_some_and(Growing::is_live);
        }
        self.stretch.advance(dt, now);
        self.strip.advance(dt, now);
        if let Some(menu) = &mut self.menu {
            menu.advance(dt, now);
        }
        if self.menu.as_ref().is_some_and(Menu::is_gone) {
            self.menu = None;
        }
        self.carry.advance(dt, now);
        self.bubble.advance(dt, now);
        if let Some(flight) = &mut self.flight {
            flight.advance(dt, now);
        }
        if self.stage.clearing
            && self.stage.morph.w.value() < 1.0
            && self.stage.morph.h.value() < 1.0
            && self.stage.morph.layers[COLLAPSED_LAYER].value() <= 0.005
            && self.bubble.is_empty()
        {
            self.stage.clearing = false;
            self.stage.morph.w.reset(0.0);
            self.stage.morph.h.reset(0.0);
            self.cache.clear();
            self.dirty = true;
        }
        laps.lap("step");
        self.measure_locals(painter);
        self.forget_unsettled();
        laps.lap("measure");
        self.refresh_panel(glyphs, painter, gpu);
        self.refresh_pieces(glyphs, painter, gpu);
        if std::mem::take(&mut self.reenter)
            && let Some(at) = self.pointer.filter(|&at| !self.bubble.covers(at))
        {
            self.entered = None;
            self.enter(at);
        }
        laps.lap("layout");
        let soon = now + self.on_beat(TICK);
        self.cache
            .retain(|_, cached| !(cached.moving && cached.redraw_at.is_some_and(|at| at <= soon)));
        self.draw_missing(glyphs, painter, gpu, now);
        laps.lap("widgets");
        self.sync_menu_icons();
        self.sync_droplets();
        self.retarget();
        self.round();
        self.rounding.advance(dt, now);
        self.aim_flight();
        let folds = self.stage.mode == Mode::Collapsed
            && !self.stage.hidden()
            && !self.stage.fullscreen
            && self.stage.morph.h.is_settled();
        if !folds {
            self.in_step = false;
        } else if self.stage.held.is_settled() {
            self.in_step |= self.stage.morph.w.is_settled();
        } else {
            let width = collapsed_width(self.bar_width(false), self.stage.hovered);
            self.in_step |= (self.stage.morph.w.value() - width).abs() < IN_STEP;
            if self.in_step {
                self.stage.morph.w.reset(width);
            }
        }
        self.stand.aim(
            self.stage.stance(),
            self.stage.morph.h.target(),
            self.look.top,
            now,
        );
        laps.lap("aim");
        let mut sprites = self.compose(glyphs, painter, gpu);
        let radius = self.body_radius();
        self.stand
            .dress(&mut sprites, self.body, radius, self.scale, self.shown_at);
        laps.lap("compose");
        self.sync_regions(compositor);
        let moved = self.sync_layer();
        laps.lap("regions");
        if !self.show(&sprites, gpu, now) && moved {
            self.layer().commit();
        }
        laps.lap("present");
        if let Some(total) = laps.over(SLOW_FRAME) {
            debug!(
                target: "island::frames",
                mode = ?self.stage.mode,
                total = ?total,
                sprites = sprites.len(),
                stages = %laps,
                "slow frame"
            );
        }
        self.frame = sprites;
        self.drew_at = now;
        let open = self.stage.mode != Mode::Collapsed;
        let morph = &self.stage.morph;
        let active = self.stage.active_layer();
        self.built.retain(|layer, _| {
            Some(*layer) == active
                || *layer == Panel::Popups.layer() && !self.stage.pieces.is_empty()
                || morph.layers[*layer].value() > 0.001
                || !morph.slides[*layer].is_settled()
        });
        let built = &self.built;
        self.eases.retain(|layer, _| built.contains_key(layer));
        self.panel_glass
            .retain(|layer, _| built.contains_key(layer));
        self.layouts.retain(|layer, _| built.contains_key(layer));
        self.growing.retain(|key, growing| {
            !growing.is_settled()
                || built
                    .values()
                    .any(|built| built.surfaces.iter().any(|surface| surface.key == *key))
        });
        self.rises.retain(|layer, _| built.contains_key(layer));
        self.texts.retain(|layer, _| built.contains_key(layer));
        let settled = self.still(|local| local.is_settled()) && self.rounding.is_settled();
        tracing::trace!(
            target: "island::frames",
            settled,
            beaming = self.beaming,
            aura = self.aura.is_lit(),
            unsettled = ?self
                .stage
                .locals
                .iter()
                .filter(|(_, local)| !local.is_settled())
                .map(|(name, _)| *name)
                .collect::<Vec<_>>(),
            "frame done"
        );
        self.pace = None;
        if settled {
            self.stage.finish_closing();
            if let Some((frames, started)) = self.frames.take() {
                debug!(
                    target: "island::frames",
                    mode = ?self.stage.mode,
                    frames,
                    took = ?started.elapsed(),
                    "animation settled"
                );
            }
            self.last_frame = None;
            // Charts slide with the clock, and countdowns run out.
            let moving = self.built.values().any(|built| {
                built
                    .charts
                    .iter()
                    .any(|chart| chart.phase.is_some_and(|phase| phase.now() < 1.0))
                    || !built.countdowns.is_empty()
            });
            let gliding = self.built.values().any(|built| {
                built.marquees.iter().any(|marquee| marquee.hover.is_none())
                    || !built.carets.is_empty()
                    || !built.pulses.is_empty()
                    || !built.pulsing.is_empty()
            }) || !self.glides.is_empty();
            self.pace = open
                .then(|| {
                    if gliding {
                        Some(BRISK)
                    } else {
                        moving.then_some(TICK)
                    }
                })
                .flatten();
        } else {
            let (frames, _) = self.frames.get_or_insert((0, now));
            *frames += 1;
            self.last_frame = Some(now);
            self.pace = self.feature_pace();
            if self.pace.is_none() {
                self.dirty = true;
            }
        }
        let soonest = [
            self.beaming.then_some(self.frame_time),
            (self.aura.is_lit()
                && !self.stage.hidden()
                && !self.stage.perching()
                && self.stage.morph.layers[COLLAPSED_LAYER].value() > 0.001)
                .then_some(TICK),
        ]
        .into_iter()
        .flatten()
        .min();
        if !self.dirty
            && let Some(soonest) = soonest
        {
            self.pace = Some(self.pace.map_or(soonest, |pace| pace.min(soonest)));
        }
        self.pace = self.pace.map(|pace| self.on_beat(pace));
        tracing::trace!(target: "island::frames", pace = ?self.pace, dirty = self.dirty, "paced");
    }

    /// Puts `sprites` on the surface, or sets up trying again; whether it went out.
    #[tracing::instrument(level = "trace", skip_all)]
    pub(super) fn show(&mut self, sprites: &[Sprite], gpu: &Gpu, now: Instant) -> bool {
        let Some(surface) = self.window.drawing() else {
            return false;
        };
        let view = View {
            chain: self.chain,
            pieces: pieces_of(&self.glass),
            ..self.stand.view(self.scale)
        };
        match gpu.draw_in(surface, sprites, self.scale, view, &mut self.damage) {
            Presented::Shown => {
                tracing::trace!(
                    target: "island::frames",
                    display = ?self.stage.display,
                    surface = self.window.surface().id().protocol_id(),
                    "shown"
                );
                return true;
            }
            Presented::Skipped => {}
            Presented::Outdated => {
                let (w, h) = self.buffer_size();
                gpu.configure(surface, w, h);
            }
            Presented::Lost => self.window.clear_window(),
        }
        self.turn.missed(now);
        false
    }
}
