//! Draws text and icons at any size between the bar's and the lock's, so they can fly from one to
//! the other without being made anew every frame.

use std::path::Path;

use crate::{
    gpu::{Fit, Gpu, Painter, Sprite},
    math::color,
    theme::FONT,
};

/// Each size something is made at is this much smaller than the one before.
const RUNG: f32 = std::f32::consts::SQRT_2;
/// Shown this much bigger than its size, something is made a rung bigger.
const STRETCHED: f32 = 1.25;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Centre,
    Left,
}

/// Where something is drawn: its middle, or its left edge halfway down.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub at: (f32, f32),
    /// Its size as a share of its own.
    pub by: f32,
    /// As a Gaussian of so many pixels.
    pub blur: f32,
    /// Come to rest, so it is drawn in whole pixels.
    pub still: bool,
}

impl Spot {
    pub fn still(at: (f32, f32)) -> Self {
        Self {
            at,
            by: 1.0,
            blur: 0.0,
            still: true,
        }
    }

    /// Where what darkens the waves behind something here is, on a screen `k` times the size it is
    /// meant for.
    pub fn shadow(self, k: f32) -> Self {
        Self {
            at: (self.at.0, self.at.1 + 2.0 * k),
            blur: 5.0 * k,
            still: false,
            ..self
        }
    }
}

/// `tint` `alpha` strong, premultiplied.
pub fn paint(tint: u32, alpha: f32) -> [f32; 4] {
    color(tint).map(|channel| channel * alpha)
}

pub struct Pen<'a> {
    pub painter: &'a mut Painter,
    pub gpu: &'a Gpu,
    pub scale: f32,
    pub out: &'a mut Vec<Sprite>,
}

/// The size to make something `size` big at to show it `by` as big: the smallest rung that is no
/// smaller than it shows.
fn rung(size: f32, by: f32) -> f32 {
    if by > STRETCHED {
        return size * RUNG;
    }
    let down = (1.0 / by.clamp(0.02, 1.0)).log(RUNG);
    size / RUNG.powi((down + 0.001).floor() as i32)
}

/// The weight to make something in to show it in `weight`, so few are made as it changes.
pub fn made_in(weight: f32) -> u16 {
    ((weight / 20.0).round() * 20.0) as u16
}

impl Pen<'_> {
    pub fn width(&mut self, text: &str, size: f32, weight: u16) -> f32 {
        self.painter.line(text, size, weight, self.scale).width
    }

    /// `text` in `weight`, or the nearest of those it is made in.
    pub fn text(
        &mut self,
        text: &str,
        (size, weight): (f32, f32),
        anchor: Anchor,
        spot: Spot,
        paint: [f32; 4],
    ) {
        if paint[3] < 0.002 || text.is_empty() {
            return;
        }
        let weight = made_in(weight);
        let direct = spot.still && spot.blur < 0.02;
        let made = if direct {
            size * spot.by
        } else {
            rung(size, spot.by)
        };
        let line = self.painter.line(text, made, weight, self.scale);
        let left = match anchor {
            Anchor::Centre => -line.width / 2.0,
            Anchor::Left => 0.0,
        };
        let top = -made * 0.6;
        if direct {
            let at = (spot.at.0 + left, spot.at.1 + top);
            self.painter
                .text(self.gpu, &line, at, paint, self.scale, self.out);
            return;
        }
        let first = self.out.len();
        self.painter
            .text(self.gpu, &line, (left, top), paint, self.scale, self.out);
        let by = size * spot.by / made;
        for sprite in &mut self.out[first..] {
            *sprite = sprite.flown(by, spot.at, spot.blur);
        }
    }

    pub fn glyph(&mut self, path: &Path, side: f32, spot: Spot, paint: [f32; 4]) {
        if paint[3] < 0.002 {
            return;
        }
        let whole = |value: f32| (value * self.scale).round() / self.scale;
        if spot.still {
            let side = whole(side * spot.by);
            let rect = [
                whole(spot.at.0 - side / 2.0),
                whole(spot.at.1 - side / 2.0),
                side,
                side,
            ];
            self.painter
                .glyph_icon(self.gpu, path, rect, paint, self.scale, self.out);
            return;
        }
        let made = whole(rung(side, spot.by)).max(1.0 / self.scale);
        let first = self.out.len();
        self.painter.glyph_icon(
            self.gpu,
            path,
            [-made / 2.0, -made / 2.0, made, made],
            paint,
            self.scale,
            self.out,
        );
        for sprite in &mut self.out[first..] {
            *sprite = sprite.flown(side * spot.by / made, spot.at, 0.0);
        }
    }

    /// `text`, or as much of it as fits in `room`.
    pub fn shortened(&mut self, text: &str, style: (f32, u16), room: f32) -> String {
        let fit = Fit {
            room: Some(room.max(0.0)),
            wraps: false,
            ellipsis: true,
            most: None,
        };
        self.painter
            .shortened(FONT, text, style, fit, self.scale)
            .unwrap_or_else(|| text.to_owned())
    }
}

#[cfg(test)]
#[path = "pen_test.rs"]
mod tests;
