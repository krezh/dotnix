//! The lit glass under the pointer on the lock's buttons.

use std::time::Instant;

use super::{ground::Ground, item::Item, pen::paint};
use crate::{
    gpu::{Sprite, inside},
    spring::Spring,
    stage::{CONTENT_IN, CONTENT_OUT, SHAPE_SPRING},
    theme::ACCENT,
};

/// Its size and corners on a screen 900 tall, round an icon 24 big.
const SIDE: f32 = 40.0;
const RADIUS: f32 = 12.0;
/// How much smaller a pressed one is.
const GIVES: f32 = 0.06;

pub struct Button {
    pub item: Item,
    lit: Spring,
    pressed: Spring,
    rect: [f32; 4],
    light: [f32; 2],
    over: bool,
    down: bool,
}

impl Button {
    pub fn new(item: Item) -> Self {
        Self {
            item,
            lit: Spring::new(0.0, CONTENT_IN, 0.002),
            pressed: Spring::new(0.0, SHAPE_SPRING, 0.002),
            rect: [0.0; 4],
            light: [0.0; 2],
            over: false,
            down: false,
        }
    }

    /// Where it is now, `by` its size, and whether it can be pressed there.
    pub fn place(&mut self, at: (f32, f32), by: f32, live: bool, ground: &Ground) {
        let side = SIDE * by * ground.k;
        self.rect = if live {
            [at.0 - side / 2.0, at.1 - side / 2.0, side, side]
        } else {
            [0.0; 4]
        };
    }

    pub fn covers(&self, at: (f32, f32)) -> bool {
        self.rect[2] > 0.0 && inside(self.rect, at)
    }

    /// Follows the pointer; whether that changes how it looks.
    pub fn point(&mut self, pointer: Option<(f32, f32)>) -> bool {
        let over = pointer.filter(|at| self.covers(*at));
        let was = std::mem::replace(&mut self.over, over.is_some());
        if let Some((x, y)) = over {
            self.light = [x - self.rect[0], y - self.rect[1]];
        }
        if was != self.over {
            if self.over {
                self.lit.retarget(1.0, CONTENT_IN);
            } else {
                self.lit.retarget(0.0, CONTENT_OUT);
            }
            self.give();
        }
        was != self.over || self.over
    }

    fn give(&mut self) {
        let pressed = f32::from(u8::from(self.over && self.down));
        self.pressed.retarget(pressed, SHAPE_SPRING);
    }

    /// The button went down; whether on this.
    pub fn press(&mut self) -> bool {
        self.down = self.over;
        self.give();
        self.down
    }

    /// The button came up; whether that presses this.
    pub fn release(&mut self) -> bool {
        let done = self.down && self.over;
        self.down = false;
        self.give();
        done
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        self.lit.advance(dt, now);
        self.pressed.advance(dt, now);
    }

    pub fn is_settled(&self) -> bool {
        self.lit.is_settled() && self.pressed.is_settled()
    }

    pub fn is_over(&self) -> bool {
        self.over
    }

    /// How big what is on it is for how it is pressed.
    pub fn give_by(&self) -> f32 {
        1.0 - GIVES * self.pressed.value().clamp(0.0, 1.0)
    }

    pub fn draw(&self, shown: f32, ground: &Ground, out: &mut Vec<Sprite>) {
        let lit = self.lit.value().clamp(0.0, 1.0) * shown;
        if lit < 0.002 || self.rect[2] <= 0.0 {
            return;
        }
        let [x, y, w, h] = self.rect;
        let inset = w * (1.0 - self.give_by()) / 2.0;
        let rect = [x + inset, y + inset, w - 2.0 * inset, h - 2.0 * inset];
        let radius = RADIUS * ground.k * w / (SIDE * ground.k);
        out.push(Sprite::shape(rect, [0.0; 4], radius, 4.0).glassed(
            paint(ACCENT, lit),
            self.light,
            self.pressed.value().clamp(0.0, 1.0),
            false,
        ));
    }
}
