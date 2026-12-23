//! How a card goes: slid off sideways, or faded where it is. The room it took closes once it is
//! mostly out of the way.

use std::time::Instant;

use crate::{
    spring::{Spring, SpringConfig},
    stage::SHAPE_SPRING,
};

/// How the room a gone card took closes.
const FOLD: SpringConfig = SpringConfig::new(260.0, 32.2, 1.0);
/// How far past its own width a card heads, so it is out of sight before its spring slows.
const PAST: f32 = 96.0;
/// How far out a card starts fading, whole until then.
const FADES_AT: f32 = 0.35;
/// How far out a card is as the room it took starts closing.
const CLEAR_AT: f32 = 0.6;

/// Which side the next card leaves by: right first, then the other each time.
#[derive(Default)]
pub struct Turns {
    left: bool,
}

impl Turns {
    fn next(&mut self) -> f32 {
        let way = if self.left { -1.0 } else { 1.0 };
        self.left = !self.left;
        way
    }
}

pub struct Exit {
    width: f32,
    x: Spring,
    /// 0 to 1 as it fades where it is.
    faded: Spring,
    /// 1 while it keeps its room, 0 once that has closed.
    fold: Spring,
}

impl Exit {
    pub fn new(width: f32) -> Self {
        Self {
            width,
            x: Spring::new(0.0, SHAPE_SPRING, 0.1),
            faded: Spring::new(0.0, SHAPE_SPRING, 0.002),
            fold: Spring::new(1.0, FOLD, 0.001),
        }
    }

    /// Off by the side whose turn it is, from `start` on.
    pub fn slide(&mut self, turns: &mut Turns, start: Instant) {
        let to = turns.next() * (self.width + PAST);
        self.x.retarget_at(to, SHAPE_SPRING, start);
    }

    /// Fades where it is.
    pub fn fade(&mut self, config: SpringConfig) {
        self.faded.retarget(1.0, config);
    }

    /// Fades where it is while its room closes, rather than after.
    pub fn melt(&mut self, config: SpringConfig) {
        self.fade(config);
        self.fold.retarget(0.0, config);
    }

    /// Gone at once.
    pub fn cut(&mut self) {
        self.fold.reset(0.0);
    }

    /// How far it is moved to the right.
    pub fn offset(&self) -> f32 {
        self.x.value()
    }

    /// How far it has faded where it is, 0 to 1.
    pub fn faded(&self) -> f32 {
        self.faded.value().clamp(0.0, 1.0)
    }

    fn slid(&self) -> f32 {
        self.x.value().abs() / self.width
    }

    /// How far out of the way it is, 0 to 1.
    pub fn out(&self) -> f32 {
        self.slid().max(self.faded.value()).clamp(0.0, 1.0)
    }

    pub fn opacity(&self) -> f32 {
        let passed = ((self.slid() - FADES_AT) / (1.0 - FADES_AT)).clamp(0.0, 1.0);
        (1.0 - passed) * (1.0 - self.faded())
    }

    /// The share of its room it still takes, 1 to 0.
    pub fn room(&self) -> f32 {
        self.fold.value().clamp(0.0, 1.0)
    }

    /// Sliding off with its room not closing yet.
    pub fn is_sliding_off(&self) -> bool {
        self.x.target() != 0.0 && !self.is_closing()
    }

    pub fn is_closing(&self) -> bool {
        self.fold.target() == 0.0
    }

    pub fn is_done(&self) -> bool {
        self.is_closing() && self.fold.is_settled()
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        self.x.advance(dt, now);
        self.faded.advance(dt, now);
        if !self.is_closing() && self.out() >= CLEAR_AT {
            self.fold.retarget(0.0, FOLD);
        }
        self.fold.advance(dt, now);
    }

    pub fn is_settled(&self) -> bool {
        self.x.is_settled() && self.faded.is_settled() && self.fold.is_settled()
    }
}

#[cfg(test)]
#[path = "exit_test.rs"]
mod tests;
