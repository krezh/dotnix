//! Pictures carried from one place to another as the same thing moves there, such as a tray app's
//! icon going from the fold into the row of icons hanging from it, or up into the bar as it is
//! pinned. Each place marks the pictures it shows by key; a key showing in a new place flies there
//! from where it showed before, on the shape spring, growing or shrinking to its new size.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use super::{
    paint::{Framing, Painter},
    renderer::{Gpu, Sprite},
};
use crate::{math::mix, picture::Picture, spring::Spring, stage::SHAPE_SPRING};

/// Where a picture shows. Where a key shows in more than one place at once, it lives in the
/// latest of these and is hidden in the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Home {
    Peek,
    Bar,
    Menu,
}

/// A picture as one place shows it this frame.
#[derive(Clone)]
pub struct Mark {
    pub key: String,
    pub home: Home,
    pub rect: [f32; 4],
    pub opacity: f32,
    pub picture: Picture,
    /// Its sprites among the ones it was drawn with, from and to.
    pub sprites: (usize, usize),
}

impl Mark {
    pub fn moved(mut self, x: f32, y: f32) -> Self {
        self.rect[0] += x;
        self.rect[1] += y;
        self
    }
}

struct Flight {
    to: Home,
    from: ([f32; 4], f32),
    /// Where it was last drawn, to start from if it turns somewhere else on the way.
    shown: ([f32; 4], f32),
    picture: Picture,
    along: Spring,
}

/// How long a key that shows nowhere is remembered where it last showed, so it still flies from
/// there when it shows again a moment later, such as a menu row that closes as its app is pinned
/// before the bar has heard.
const LINGER: Duration = Duration::from_millis(400);

/// Where a key last showed, and when.
struct Seen {
    home: Home,
    rect: [f32; 4],
    opacity: f32,
    at: Instant,
}

#[derive(Default)]
pub struct Carry {
    last: HashMap<String, Seen>,
    flights: HashMap<String, Flight>,
}

fn lerp(from: [f32; 4], to: [f32; 4], at: f32) -> [f32; 4] {
    std::array::from_fn(|index| mix(from[index], to[index], at))
}

impl Carry {
    /// Takes this frame's `marks`: a key that lives somewhere new starts flying there.
    pub fn aim(&mut self, marks: &[Mark]) {
        let mut homes: HashMap<&str, &Mark> = HashMap::new();
        for mark in marks {
            match homes.get(mark.key.as_str()) {
                Some(other) if other.home >= mark.home => {}
                _ => {
                    homes.insert(&mark.key, mark);
                }
            }
        }
        for (key, mark) in &homes {
            let Some(seen) = self.last.get(*key) else {
                continue;
            };
            let turning = self
                .flights
                .get(*key)
                .is_some_and(|flight| flight.to != mark.home);
            if seen.home == mark.home && !turning {
                continue;
            }
            let from = match self.flights.get(*key) {
                Some(flight) => flight.shown,
                None => (seen.rect, seen.opacity),
            };
            let mut along = Spring::new(0.0, SHAPE_SPRING, 0.001);
            along.retarget(1.0, SHAPE_SPRING);
            self.flights.insert(
                (*key).to_owned(),
                Flight {
                    to: mark.home,
                    from,
                    shown: from,
                    picture: mark.picture.clone(),
                    along,
                },
            );
        }
        self.flights.retain(|key, flight| {
            homes
                .get(key.as_str())
                .is_some_and(|mark| mark.home == flight.to)
        });
        let now = Instant::now();
        self.last
            .retain(|key, seen| !homes.contains_key(key.as_str()) && now - seen.at < LINGER);
        for (key, mark) in homes {
            self.last.insert(
                key.to_owned(),
                Seen {
                    home: mark.home,
                    rect: mark.rect,
                    opacity: mark.opacity,
                    at: now,
                },
            );
        }
    }

    /// Whether the picture of `key` at `home` is left out: the key lives elsewhere, or is on its
    /// way there.
    pub fn hides(&self, key: &str, home: Home) -> bool {
        self.flights.contains_key(key) || self.last.get(key).is_some_and(|seen| seen.home != home)
    }

    /// Each picture on its way, between where it set off and its mark this frame.
    pub fn sprites(
        &mut self,
        marks: &[Mark],
        painter: &mut Painter,
        gpu: &Gpu,
        scale: f32,
        out: &mut Vec<Sprite>,
    ) {
        for (key, flight) in &mut self.flights {
            let Some(mark) = marks
                .iter()
                .find(|mark| mark.key == *key && mark.home == flight.to)
            else {
                continue;
            };
            let along = flight.along.value();
            let rect = lerp(flight.from.0, mark.rect, along);
            let opacity = mix(flight.from.1, mark.opacity, along).clamp(0.0, 1.0);
            flight.shown = (rect, opacity);
            let first = out.len();
            painter.picture(
                gpu,
                &flight.picture,
                Framing::Contain,
                mark.rect,
                scale,
                out,
            );
            let [x, y, w, h] = mark.rect;
            let (sx, sy) = (rect[2] / w.max(0.01), rect[3] / h.max(0.01));
            for sprite in &mut out[first..] {
                let [left, top, width, height] = sprite.rect;
                sprite.rect = [
                    rect[0] + (left - x) * sx,
                    rect[1] + (top - y) * sy,
                    width * sx,
                    height * sy,
                ];
                *sprite = sprite.faded(opacity);
            }
        }
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        for flight in self.flights.values_mut() {
            flight.along.advance(dt, now);
        }
        self.flights.retain(|_, flight| !flight.along.is_settled());
    }

    pub fn is_settled(&self) -> bool {
        self.flights.is_empty()
    }
}
