//! A panel growing out of the droplet that opened it, or shrinking back into it, while the bar
//! stays behind and the glass moves over it.

use std::time::Instant;

use crate::{
    merge::Split,
    spring::Spring,
    stage::{COLLAPSED_H, SHAPE_SPRING},
};

pub struct Flight {
    /// How far the island's left and right edges are from where they are while it stands in the
    /// middle.
    left: Spring,
    right: Spring,
    /// How far out it is: 0 in the middle, 1 at the droplet.
    away: Spring,
    /// How wide the bar left behind is at most.
    bar: Spring,
}

fn aim(spring: &mut Spring, target: f32) {
    if (spring.target() - target).abs() > 0.01 {
        spring.follow(target);
    }
}

impl Flight {
    fn new((left, right, away): (f32, f32, f32), bar: f32) -> Self {
        Self {
            left: Spring::new(left, SHAPE_SPRING, 0.1),
            right: Spring::new(right, SHAPE_SPRING, 0.1),
            away: Spring::new(away, SHAPE_SPRING, 0.002),
            bar: Spring::new(bar, SHAPE_SPRING, 0.1),
        }
    }

    /// Off from the droplet spanning `drop`, with the bar spanning `bar` left behind; each is a
    /// left and a right edge.
    pub fn from_droplet(drop: (f32, f32), bar: (f32, f32)) -> Self {
        Self::new((drop.0 - bar.0, drop.1 - bar.1, 1.0), bar.1 - bar.0)
    }

    /// Off from the middle, where the bar comes back `bar` wide.
    pub fn from_middle(bar: f32) -> Self {
        Self::new((0.0, 0.0, 0.0), bar)
    }

    /// Heads for the droplet spanning `drop` beside the bar spanning `bar`, or for the middle.
    pub fn head(&mut self, to: Option<((f32, f32), (f32, f32))>) {
        let (left, right, away) = to.map_or((0.0, 0.0, 0.0), |(drop, bar)| {
            aim(&mut self.bar, bar.1 - bar.0);
            (drop.0 - bar.0, drop.1 - bar.1, 1.0)
        });
        aim(&mut self.left, left);
        aim(&mut self.right, right);
        aim(&mut self.away, away);
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        for spring in [
            &mut self.left,
            &mut self.right,
            &mut self.away,
            &mut self.bar,
        ] {
            spring.advance(dt, now);
        }
    }

    pub fn is_settled(&self) -> bool {
        [&self.left, &self.right, &self.away, &self.bar]
            .into_iter()
            .all(Spring::is_settled)
    }

    /// Where the island is, given where it would stand in the middle.
    pub fn body(&self, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
        let (left, right) = (self.left.value(), self.right.value());
        [x + left, y, (w - left + right).max(0.0), h]
    }

    /// The bar left behind the island that would stand at `middle`. It draws in by `radius` as
    /// the island takes its place, so it never shows past the island's round corners.
    pub fn bar(&self, [x, y, w, _]: [f32; 4], radius: f32) -> [f32; 4] {
        let inset = radius * (1.0 - self.away.value().clamp(0.0, 1.0));
        let width = (w.min(self.bar.value()) - 2.0 * inset).max(0.0);
        [x + (w - width) / 2.0, y, width, COLLAPSED_H]
    }
}

/// `bar`, left behind, as part of the glass of the island at `body`, with the droplets in `chain`.
/// Those on the other side of the island than of the bar stand free, as what joins them to what
/// they split off is drawn by the side of the island they are on.
pub fn left_behind(bar: [f32; 4], body: [f32; 4], chain: &mut Vec<Split>) {
    let middle = |[x, _, w, _]: [f32; 4]| x + w / 2.0;
    let (bar_middle, body_middle) = (middle(bar), middle(body));
    for split in chain.iter_mut() {
        let at = split.x + split.width / 2.0;
        if (at < bar_middle) != (at < body_middle) {
            split.waist = 0.0;
            split.thread = 0.0;
            split.cut = None;
        }
    }
    chain.insert(
        0,
        Split {
            x: bar[0],
            width: bar[2],
            anchor: bar[0],
            ..Split::default()
        },
    );
}

#[cfg(test)]
#[path = "flight_test.rs"]
mod tests;
