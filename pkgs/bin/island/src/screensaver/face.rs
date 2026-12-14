//! Where the time and the date are on a screen, and how big.

use std::time::Duration;

use crate::lock::Ground;

/// Their sizes on a screen 900 tall, and how far down they are there.
const TIME: (f32, f32) = (126.0, 416.0);
const DATE: (f32, f32) = (35.0, 509.0);
/// How far either reaches from its middle, sideways and up or down, in its own size.
const TIME_ROOM: (f32, f32) = (1.6, 0.5);
const DATE_ROOM: (f32, f32) = (8.6, 0.8);
/// How far they wander, as a share of the screen, and how fast.
const WANDERS: f32 = 0.04;
const PACE: (f64, f64) = (0.011, 0.009);
/// How strong what darkens the waves behind them is.
pub const SHADOW: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub time: (f32, f32),
    pub date: (f32, f32),
    pub time_size: f32,
    pub date_size: f32,
    /// How many times the size it is meant for the screen is.
    pub k: f32,
}

impl Face {
    pub fn at(size: (f32, f32), elapsed: Duration, drifts: bool) -> Self {
        let ground = Ground::new(size);
        let time = elapsed.as_secs_f64();
        let wander = |pace: f64, side: f32| {
            if drifts {
                (time * pace).sin() as f32 * side * WANDERS
            } else {
                0.0
            }
        };
        let (dx, dy) = (wander(PACE.0, size.0), wander(PACE.1, size.1));
        let place = |y: f32| {
            let (x, y) = ground.middle(800.0, y);
            (x + dx, y + dy)
        };
        Self {
            time: place(TIME.1),
            date: place(DATE.1),
            time_size: TIME.0 * ground.k,
            date_size: DATE.0 * ground.k,
            k: ground.k,
        }
    }

    /// Where the two are written, with room for their shadow and the longest date: the left, the
    /// top, the right and the bottom of each.
    pub fn written(&self) -> [[f32; 4]; 2] {
        let around = |(x, y): (f32, f32), size: f32, (wide, high): (f32, f32)| {
            let (wide, high) = (size * wide, size * high);
            [x - wide, y - high, x + wide, y + high]
        };
        [
            around(self.time, self.time_size, TIME_ROOM),
            around(self.date, self.date_size, DATE_ROOM),
        ]
    }
}
