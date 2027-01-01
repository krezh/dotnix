//! Shapes in a square, as data: what something with its own drawing paints, for any frontend.

use std::f32::consts::PI;

/// Points along a whole turn of an arc.
const TURN_POINTS: f32 = 48.0;

/// Red, green, blue and alpha, each from 0 to 1.
pub type Color = [f32; 4];

pub enum Shape {
    Fill {
        points: Vec<(f32, f32)>,
        color: Color,
    },
    Stroke {
        points: Vec<(f32, f32)>,
        width: f32,
        color: Color,
    },
    /// With round ends.
    Line {
        from: (f32, f32),
        to: (f32, f32),
        width: f32,
        color: u32,
        opacity: f32,
    },
}

/// Points are from the square's top left.
pub struct Drawing {
    pub side: f32,
    pub shapes: Vec<Shape>,
}

/// An arc of a ring `width` thick filling a square `side` wide, from `from` to `to`, in turns
/// clockwise from the top.
pub fn arc(side: f32, width: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    let middle = side / 2.0;
    let radius = (side - width) / 2.0;
    let points = ((to - from) * TURN_POINTS).ceil().max(1.0) as usize;
    (0..=points)
        .map(|point| {
            let turn = from + (to - from) * point as f32 / points as f32;
            let angle = 2.0 * PI * turn - PI / 2.0;
            (middle + radius * angle.cos(), middle + radius * angle.sin())
        })
        .collect()
}
