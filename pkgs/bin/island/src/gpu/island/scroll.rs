use std::time::Instant;

use super::{
    state::{Island, Over},
    ui::IslandUi,
};
use crate::{
    components::overscroll::{REACH, settle},
    components::search::RowScroll,
    config::Widget,
    gpu::renderer::inside,
    panel::SharedString,
    spring::{Spring, Wheel, unrubber},
    stage::{Mode, SHAPE_SPRING},
};

pub const PIXELS_PER_NOTCH: f32 = 50.0;
const LINES_PER_NOTCH: f32 = 3.0;
/// How far a notch of the wheel scrolls a panel.
const WHEEL_PIXELS: f32 = 69.0;
const ROW_PIXELS: f32 = 48.0;

impl Island {
    /// Moves what scrolls in `key` to its offset, laying the panel out again only if it holds
    /// something drawn apart from its sprites or left out what now comes into view.
    fn rescrolled(&mut self, key: &SharedString) {
        self.dirty = true;
        let Some(layer) = self.stage.active_layer() else {
            return;
        };
        let Some(built) = self.built.get_mut(&layer) else {
            return;
        };
        if built.outscrolled(key, &self.offsets) {
            self.stale = true;
        } else {
            built.rescroll(&self.offsets);
        }
    }

    /// How far what scrolls in `key` is pulled past its end.
    pub(super) fn stretch_of(&self, key: &SharedString) -> f32 {
        self.overs.get(key).map_or(0.0, |over| over.stretch.value())
    }

    /// `touch` is a touchpad, which pulls past the ends; a wheel stops at them.
    pub fn scroll(&mut self, delta: f32, touch: bool) {
        let Some(at) = self.pointer else {
            return;
        };
        if let Some(menu) = self
            .menu
            .as_mut()
            .filter(|menu| menu.is_open() && inside(menu.rect, at))
        {
            let pixels = if touch {
                PIXELS_PER_NOTCH
            } else {
                WHEEL_PIXELS
            };
            menu.scroll(-delta * pixels, touch);
            self.dirty = true;
            return;
        }
        let local = self.in_panel(at);
        let rows = self
            .active_built()
            .and_then(|built| built.under(local).find_map(|hit| hit.on_rows.clone()));
        if let Some(RowScroll::Smooth { by, .. }) = rows {
            let pixels = if touch {
                PIXELS_PER_NOTCH
            } else {
                WHEEL_PIXELS
            };
            by((-delta * pixels, touch), &mut IslandUi { island: self });
            self.reenter = true;
            return;
        }
        if let Some(RowScroll::Steps(rows)) = rows {
            let per_notch = if touch {
                PIXELS_PER_NOTCH / ROW_PIXELS
            } else {
                LINES_PER_NOTCH
            };
            let total = self.rows_scrolled - delta * per_notch;
            let moved = total.trunc();
            self.rows_scrolled = total - moved;
            if moved != 0.0 {
                rows(moved as i32, &mut IslandUi { island: self });
                self.reenter = true;
            }
            return;
        }
        let area = self.active_built().and_then(|built| {
            built
                .scrolling
                .iter()
                .rev()
                .find(|area| {
                    let [left, top, right, bottom] = area.seen;
                    inside([left, top, right - left, bottom - top], local)
                })
                .map(|area| (area.key.clone(), area.reach, area.now(&self.offsets)))
        });
        if let Some((key, reach, current)) = area {
            if reach <= 0.0 {
                self.wheels.remove(&key);
                return;
            }
            if touch {
                self.wheels.remove(&key);
                let moved = delta * PIXELS_PER_NOTCH;
                let offset = self.offsets.entry(key.clone()).or_insert(current);
                let over = self.overs.entry(key.clone()).or_insert_with(|| Over {
                    pull: 0.0,
                    last: None,
                    stretch: Spring::new(0.0, SHAPE_SPRING, 0.1),
                });
                let (mut pull, y) = settle(over.pull, moved - *offset, moved, reach);
                let showing = over.stretch.value();
                if over.pull == 0.0 && pull * showing > 0.0 {
                    pull += unrubber(showing, REACH);
                }
                over.pull = pull;
                if pull != 0.0 {
                    over.last = Some(Instant::now());
                }
                *offset = -y;
                self.rescrolled(&key);
                return;
            }
            let offset = self.offsets.entry(key.clone()).or_insert(current);
            self.wheels
                .entry(key)
                .or_insert_with(|| Wheel::new(*offset))
                .turn(-delta * WHEEL_PIXELS, reach);
            self.dirty = true;
            return;
        }
        let scroll = self.answer_at(at, |hit| hit.on_scroll.clone());
        if let Some(scroll) = scroll {
            scroll(delta, &mut IslandUi { island: self });
            return;
        }
        if self.stage.mode == Mode::Collapsed
            && inside(self.body, at)
            && let Some(Widget(name)) = self.stage.layout.rim
            && let Some(feature) = self.stage.features.get(name)
        {
            feature.rim_scrolled(delta);
        }
    }
}

impl Island {
    pub(super) fn advance_wheels(&mut self, dt: f32, now: Instant) {
        if self.wheels.is_empty() {
            return;
        }
        let Some(built) = self
            .stage
            .active_layer()
            .and_then(|layer| self.built.get_mut(&layer))
        else {
            self.wheels.clear();
            return;
        };
        self.wheels.retain(|key, wheel| {
            let Some(area) = built.scrolling.iter().find(|area| &area.key == key) else {
                return false;
            };
            let Some(offset) = self.offsets.get_mut(key) else {
                return false;
            };
            let moving = wheel.advance(offset, area.reach, dt, now);
            self.stale |= built.outscrolled(key, &self.offsets);
            moving
        });
        if !self.stale {
            built.rescroll(&self.offsets);
        }
    }
}
