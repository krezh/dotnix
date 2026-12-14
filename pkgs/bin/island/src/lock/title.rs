//! The song's title on its way between the bar, where it scrolls round when it is too long, and the
//! lock, where it is cut short.

use std::time::Instant;

use super::pen::{Anchor, Pen, Spot, made_in};
use crate::{
    components::marquee::{FADE, GAP, SPEED},
    math::{mix, smooth, smoothstep},
    portrait::{Ink, Piece},
    time::monotonic_at,
};

/// How the bar scrolls it at one moment.
pub struct Scroll {
    /// Seconds it has been scrolling.
    since: f32,
    /// How much of it shows, and its size there.
    slot: f32,
    size: f32,
}

impl Scroll {
    /// `None` if it all fits.
    pub fn of(piece: &Piece, now: Instant) -> Option<Self> {
        let Ink::Text {
            size,
            scrolling: Some(since),
            ..
        } = piece.ink
        else {
            return None;
        };
        Some(Self {
            since: (monotonic_at(now).as_secs_f64() - since) as f32,
            slot: piece.rect[2],
            size,
        })
    }

    /// Draws the `whole` of it scrolled as in the bar, coming to rest as `short` once `p` is 1,
    /// where it has `room`.
    pub fn draw(
        &self,
        (whole, short): (&str, &str),
        (size, weight): (f32, f32),
        (room, p): (f32, f32),
        spot: Spot,
        paint: [f32; 4],
        pen: &mut Pen<'_>,
    ) {
        // How many times as big as in the bar.
        let grown = size * spot.by / self.size;
        let width = pen.width(whole, size, made_in(weight)) * spot.by;
        let lap = width + GAP * grown;
        let moved = (self.since * SPEED * grown) % lap;
        // To its start by the shorter way.
        let moved = if moved > lap / 2.0 {
            moved - lap
        } else {
            moved
        };
        let moved = moved * (1.0 - smooth(0.0, 0.6, p));
        let wide = mix(self.slot * grown, room, p);
        let fade = FADE * grown;
        let (left, middle) = spot.at;
        let cut = smooth(0.6, 0.95, p);
        for start in [-moved - lap, -moved, -moved + lap] {
            if start > wide || start + width < 0.0 {
                continue;
            }
            let first = pen.out.len();
            let at = Spot {
                at: (left + start, middle),
                ..spot
            };
            let strength = 1.0 - cut;
            pen.text(
                whole,
                (size, weight),
                Anchor::Left,
                at,
                paint.map(|channel| channel * strength),
            );
            for sprite in &mut pen.out[first..] {
                let at = sprite.rect[0] + sprite.rect[2] / 2.0 - left;
                let leaving = smoothstep(at / fade);
                let edge =
                    smoothstep((wide - at) / fade).min(mix(leaving, 1.0, smooth(0.0, 0.4, p)));
                *sprite = sprite.faded(edge).within([
                    left - 1.0,
                    middle - size,
                    left + wide,
                    middle + size,
                ]);
            }
        }
        pen.text(
            short,
            (size, weight),
            Anchor::Left,
            spot,
            paint.map(|channel| channel * cut),
        );
    }
}
