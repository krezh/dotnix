//! A moving border showing something is busy, such as a refresh on its way.

use std::{
    f32::consts::{FRAC_PI_2, TAU},
    time::Duration,
};

use crate::theme::SKY;

/// A lap round something small; round something long it goes no faster than [`MOST_SPEED`].
pub const LAP: Duration = Duration::from_millis(2400);
/// In pixels a second, so the beam glides rather than races round something wide.
const MOST_SPEED: f32 = 360.0;
/// The longest the beam gets, in pixels.
const MOST_BEAM: f32 = 260.0;
pub const FADE: Duration = Duration::from_millis(260);
/// A fraction of the way round from the top-left.
pub const START: f32 = 0.12;
/// The fraction of the edge the beam covers.
const BEAM: f32 = 0.3;
/// The height the beam's width is drawn for; it scales with what it runs round.
pub const UNIT_H: f32 = 30.0;
/// How thick the beam is round something [`UNIT_H`] tall.
const WIDTH: f32 = 1.6;
/// Between the dots that make up the beam.
const STEP: f32 = 0.6;
/// How bright the beam is at its middle.
const PEAK: f32 = 0.95;

pub struct Edge {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub radius: f32,
    /// How thick the beam is, 1 for something [`UNIT_H`] tall.
    pub scale: f32,
}

/// What a beam is drawn in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hue(pub u32);

/// The beam of something busy that has no color of its own.
pub const ENERGY: Hue = Hue(SKY);

impl Hue {
    /// A beam in one color, such as that of what is under way.
    pub fn of(color: u32) -> Self {
        Self(color)
    }
}

/// One of the dots a beam is made of.
pub struct Dot {
    pub at: (f32, f32),
    pub diameter: f32,
    pub color: u32,
    pub alpha: f32,
}

impl Edge {
    fn length(&self) -> f32 {
        2.0 * (self.width - 2.0 * self.radius)
            + 2.0 * (self.height - 2.0 * self.radius)
            + TAU * self.radius
    }

    /// `u` of the way round, clockwise from the start of the top edge.
    fn point(&self, u: f32) -> (f32, f32) {
        let Edge {
            x,
            y,
            width,
            height,
            radius: r,
            ..
        } = *self;
        let across = width - 2.0 * r;
        let down = height - 2.0 * r;
        let arc = FRAC_PI_2 * r;
        let corner = |cx: f32, cy: f32, from: f32, d: f32| {
            let angle = from + if r > 0.0 { d / r } else { 0.0 };
            (cx + r * angle.cos(), cy + r * angle.sin())
        };
        let mut d = u.rem_euclid(1.0) * self.length();
        if d < across {
            return (x + r + d, y);
        }
        d -= across;
        if d < arc {
            return corner(x + width - r, y + r, -FRAC_PI_2, d);
        }
        d -= arc;
        if d < down {
            return (x + width, y + r + d);
        }
        d -= down;
        if d < arc {
            return corner(x + width - r, y + height - r, 0.0, d);
        }
        d -= arc;
        if d < across {
            return (x + width - r - d, y + height);
        }
        d -= across;
        if d < arc {
            return corner(x + r, y + height - r, FRAC_PI_2, d);
        }
        d -= arc;
        if d < down {
            return (x, y + height - r - d);
        }
        d -= down;
        corner(x + r, y + r, -2.0 * FRAC_PI_2, d.min(arc))
    }
}

/// How far round the head is after `laps` laps of [`LAP`], slowed to [`MOST_SPEED`] round `edge`.
pub fn travelled(edge: &Edge, laps: f32) -> f32 {
    let length = edge.length();
    let lap = LAP.as_secs_f32().max(length / MOST_SPEED);
    laps * LAP.as_secs_f32() / lap
}

/// The front is `laps` laps of [`LAP`] on, as [`travelled`] has it: an even line that brightens
/// from nothing to its middle and fades out again to its front.
pub fn dots(edge: &Edge, laps: f32, opacity: f32, hue: Hue) -> Vec<Dot> {
    let diameter = WIDTH * edge.scale;
    let phase = travelled(edge, laps);
    let length = edge.length();
    let beam = BEAM.min(MOST_BEAM / length.max(1.0));
    let dots = ((beam * length / STEP).ceil() as usize).max(24);
    (0..=dots)
        .map(|index| {
            let along = index as f32 / dots as f32;
            let lit = 1.0 - (2.0 * along - 1.0).abs();
            // Each spot is covered by about `diameter / STEP` overlapping dots, so each dot is
            // fainter than the beam is meant to look there.
            let target = lit * PEAK * opacity;
            Dot {
                at: edge.point(phase - beam * (1.0 - along)),
                diameter,
                color: hue.0,
                alpha: 1.0 - (1.0 - target).powf(STEP / diameter),
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "energy_test.rs"]
mod tests;
