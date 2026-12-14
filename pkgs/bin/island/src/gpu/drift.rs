//! A slow bend that never repeats itself, for pictures that flow behind glass.

use std::{f64::consts::TAU, time::Duration};

/// Takes a place in screen heights, so a wide screen bends as much as a narrow one.
pub(super) const DRIFT: &str = r"
// How much it bends, then how far along each of its six waves is.
struct Drift { first: vec4<f32>, rest: vec4<f32> }

fn drifted(at: vec2<f32>, drift: Drift) -> vec2<f32> {
    var bend = vec2<f32>(
        sin(at.y * 3.1 + drift.first.y) + 0.6 * sin(at.y * 5.3 - at.x * 2.2 + drift.first.z),
        sin(at.x * 2.7 + drift.first.w) + 0.6 * sin(at.x * 4.6 + at.y * 2.9 + drift.rest.x),
    );
    let bent = at + bend * 0.16;
    bend += 0.7 * vec2<f32>(sin(bent.y * 6.1 + drift.rest.y), sin(bent.x * 5.2 + drift.rest.z));
    return bend * drift.first.x;
}
";

/// Radians each wave goes on by in a second.
const SPEEDS: [f64; 6] = [0.496, -0.368, -0.432, 0.304, -0.592, 0.528];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drift {
    /// From 0 to 1.
    pub by: f32,
    along: [f32; 6],
}

impl Drift {
    /// As it is so long after it began, `by` as strong as it gets.
    pub fn at(elapsed: Duration, by: f32) -> Self {
        let gone = elapsed.as_secs_f64();
        Self {
            by,
            along: SPEEDS.map(|speed| (gone * speed).rem_euclid(TAU) as f32),
        }
    }

    pub(super) fn uniform(&self) -> [f32; 8] {
        let [a, b, c, d, e, f] = self.along;
        [self.by, a, b, c, d, e, f, 0.0]
    }
}

#[cfg(test)]
#[path = "drift_test.rs"]
mod tests;
