//! A new app joining the folded tray: a drop of the bar's glass carrying its icon pops up below the
//! fold, and before the pop has settled rises into the bar and melts into it.

use std::time::Instant;

use crate::{
    math::smooth,
    spring::{Spring, SpringConfig},
    stage::{COLLAPSED_H, CONTENT_OUT},
};

/// The pop: response 0.65 s with a little overshoot.
const POP: SpringConfig = SpringConfig::new(93.4, 15.46, 1.0);
/// Up into the bar: response 0.45 s, none.
const MERGE: SpringConfig = SpringConfig::new(195.0, 27.9, 1.0);
/// Its icon coming in: response 0.35 s.
const WORDS: SpringConfig = SpringConfig::new(322.3, 35.9, 1.0);
pub(super) const RADIUS: f32 = 12.5;
/// Between the bar's bottom edge and the drop as it pops up.
const GAP: f32 = 12.0;
/// How softly it blends into the bar, so a neck grows as it nears it.
pub(super) const BLEND: f32 = 14.0;
/// How far up the pop has to be for the rise to start, and to be under way in full: the rise
/// follows the pop, so the two are one motion.
const RISE_FROM: f32 = 0.55;
const RISE_BY: f32 = 0.95;
/// How close to the bar its edge comes before its icon goes.
const TOUCH: f32 = 2.0;

pub(super) struct Arrival {
    pub key: String,
    radius: Spring,
    rise: Spring,
    words: Spring,
    inside: bool,
}

impl Arrival {
    pub fn new(key: String) -> Self {
        let mut radius = Spring::new(0.0, POP, 0.005);
        radius.retarget(RADIUS, POP);
        let mut words = Spring::new(0.0, WORDS, 0.002);
        words.retarget(1.0, WORDS);
        Self {
            key,
            radius,
            rise: Spring::new(0.0, MERGE, 0.001),
            words,
            inside: false,
        }
    }

    /// From where it pops up to the bar's middle.
    fn travel() -> f32 {
        COLLAPSED_H / 2.0 + GAP + RADIUS
    }

    /// Its middle below the bar's middle.
    pub fn below(&self) -> f32 {
        Self::travel() * (1.0 - self.rise.value())
    }

    pub fn radius(&self) -> f32 {
        self.radius.value().max(0.0)
    }

    pub fn opacity(&self) -> f32 {
        self.words.value().clamp(0.0, 1.0)
    }

    /// Whether it has gone into the bar, so its app is in the fold.
    pub fn landed(&self) -> bool {
        self.inside
    }

    pub fn is_done(&self) -> bool {
        self.inside && self.rise.value() > 0.995
    }

    /// Moves it on; when it first goes into the bar, how fast it was rising, in points a second.
    pub fn advance(&mut self, dt: f32, now: Instant) -> Option<f32> {
        self.radius.advance(dt, now);
        let aim = smooth(RISE_FROM, RISE_BY, self.radius.value() / RADIUS);
        if aim > self.rise.target() {
            self.rise.retarget(aim, MERGE);
        }
        let before = self.below();
        self.rise.advance(dt, now);
        let speed = if dt > 0.0 {
            (before - self.below()) / dt
        } else {
            0.0
        };
        let gap = self.below() - self.radius() - COLLAPSED_H / 2.0;
        if gap < TOUCH && self.words.target() != 0.0 {
            self.words.retarget(0.0, CONTENT_OUT);
        }
        self.words.advance(dt, now);
        if !self.inside && self.below() < COLLAPSED_H / 2.0 {
            self.inside = true;
            return Some(speed);
        }
        None
    }
}
