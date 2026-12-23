use super::state::Island;
use crate::{
    config::{Side, Widget},
    gpu::flight::Flight,
    stage::{COLLAPSED_H, Mode, SURFACE_W},
};

impl Island {
    /// Sends the island out of the droplet one of `inside`, the widgets whose panel is open,
    /// stands in, or back to the droplet of the panel that just closed.
    pub(super) fn sync_flight(&mut self, carried: &[(Widget, f32, Side)], inside: &[Widget]) {
        let morph = &self.stage.morph;
        let barlike = (morph.h.value() - COLLAPSED_H).abs() < 1.5;
        let free = morph.sized
            && !self.stage.fullscreen
            && !self.stage.hidden()
            && !self.stage.stance().centered();
        let collapsed = self.stage.mode == Mode::Collapsed;
        if free
            && !collapsed
            && barlike
            && self.flight.is_none()
            && let Some(drop) = self.bubble.take_off(inside)
        {
            let [x, _, w, _] = self.body;
            self.flight = Some(Flight::from_droplet(drop, (x, x + w)));
        }
        let closed = self
            .stage
            .closing
            .filter(|_| free && collapsed && (!barlike || self.flight.is_some()))
            .and_then(|name| {
                carried.iter().copied().find(|(Widget(widget), ..)| {
                    self.stage
                        .features
                        .owning(widget)
                        .is_some_and(|feature| feature.name() == name)
                })
            });
        self.bubble.come_back(free && collapsed, closed);
        if self.bubble.landing() && self.flight.is_none() {
            let bar = self.stage.morph.w.target();
            self.flight = Some(Flight::from_middle(bar));
        }
    }

    /// Keeps the island on its way to the droplet, or to the middle, and ends the way once it is
    /// there.
    pub(super) fn aim_flight(&mut self) {
        let Some(flight) = &mut self.flight else {
            return;
        };
        let morph = &self.stage.morph;
        let goal = morph.w.target();
        let left = ((SURFACE_W - goal) / 2.0 * self.scale).round() / self.scale;
        let bar = (left, left + goal);
        let rest = self.bubble.rest(bar, self.look.top, self.scale);
        flight.head(rest.map(|drop| (drop, bar)));
        let arrived =
            flight.is_settled() && (rest.is_none() || morph.w.is_settled() && morph.h.is_settled());
        if !arrived {
            return;
        }
        self.flight = None;
        if rest.is_some() {
            self.bubble.land();
            if self.pointer.is_some_and(|at| at.0 < bar.0 || at.0 > bar.1) {
                self.hover(false);
            }
        }
        self.dirty = true;
    }
}
