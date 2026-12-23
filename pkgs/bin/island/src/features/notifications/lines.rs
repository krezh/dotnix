//! The bar's missed notifications as lines, one for each in its app's color, the newest on top and
//! a critical one above that; two faint ones while nothing is missed.

use std::time::Instant;

use super::State;
use crate::{
    bar::WIDGET_H,
    drawing::{Drawing, Shape},
    spring::Spring,
    stage::SHAPE_SPRING,
    theme::{ACCENT, CRITICAL, OVERLAY1, SURFACE2, app_color, mix},
};

pub const BOX: f32 = 15.0;
pub const MOST: usize = 4;
const THICK: f32 = 3.0;
const STEP: f32 = 5.0;
const SHORT: f32 = 11.0;
const REST: [f32; 2] = [BOX, 7.0];
const SLASH_FROM: f32 = 1.25;
const SLASH_REACH: f32 = 12.5;
const SLASH_W: f32 = 1.25;
/// Half of what the slash cuts out of a line, along it.
const CUT: f32 = 2.65;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Rest(usize),
    Missed(u32),
}

/// The top and width of each line for `count` missed, on the widget's whole pixels.
pub fn layout(count: usize) -> Vec<(f32, f32)> {
    let lines = if count == 0 {
        REST.len()
    } else {
        count.min(MOST)
    };
    let tall = lines as f32 * STEP - (STEP - THICK);
    let first = ((WIDGET_H - tall) / 2.0).floor() - (WIDGET_H - BOX) / 2.0;
    (0..lines)
        .map(|index| {
            let width = match (count, index % 2) {
                (0, _) => REST[index],
                (_, 0) => BOX,
                _ => SHORT,
            };
            (first + index as f32 * STEP, width)
        })
        .collect()
}

/// Left and right of what is left of a line `width` wide, its middle at `y`, with the slash
/// `slashed` of the way in.
pub fn pieces(y: f32, width: f32, slashed: f32) -> Vec<(f32, f32)> {
    let crossed = (0.0..=BOX).contains(&y);
    if slashed < 0.01 || !crossed {
        return vec![(0.0, width)];
    }
    let cut = CUT * slashed.min(1.0);
    [(0.0, (y - cut).min(width)), (y + cut, width)]
        .into_iter()
        .filter(|(left, right)| right - left >= THICK)
        .collect()
}

/// The first few to show, as id and color, those critical first.
pub fn marks(state: &State) -> Vec<(u32, u32)> {
    let (critical, others): (Vec<_>, Vec<_>) = state.missed.iter().partition(|item| item.critical);
    critical
        .into_iter()
        .chain(others)
        .take(MOST)
        .map(|item| {
            let color = if item.critical {
                CRITICAL
            } else if state.dnd {
                OVERLAY1
            } else {
                app_color(&item.app)
            };
            (item.id, color)
        })
        .collect()
}

fn at(spring: &Spring) -> f32 {
    if spring.is_settled() {
        spring.target()
    } else {
        spring.value()
    }
}

fn aim(spring: &mut Spring, target: f32, animate: bool) {
    if animate {
        spring.retarget(target, SHAPE_SPRING);
    } else {
        spring.reset(target);
    }
}

struct Tint {
    from: u32,
    to: u32,
    share: Spring,
}

impl Tint {
    fn new(color: u32) -> Self {
        Self {
            from: color,
            to: color,
            share: Spring::new(1.0, SHAPE_SPRING, 0.002),
        }
    }

    fn color(&self) -> u32 {
        mix(self.from, self.to, at(&self.share))
    }

    fn aim(&mut self, color: u32, animate: bool) {
        if !animate {
            *self = Self::new(color);
        } else if self.to != color {
            self.from = self.color();
            self.to = color;
            self.share.reset(0.0);
            self.share.retarget(1.0, SHAPE_SPRING);
        }
    }
}

struct Line {
    key: Key,
    y: Spring,
    width: Spring,
    shown: Spring,
    tint: Tint,
}

impl Line {
    fn new(key: Key, (y, width): (f32, f32), color: u32) -> Self {
        Self {
            key,
            y: Spring::new(y, SHAPE_SPRING, 0.01),
            width: Spring::new(width, SHAPE_SPRING, 0.01),
            shown: Spring::new(0.0, SHAPE_SPRING, 0.002),
            tint: Tint::new(color),
        }
    }

    fn springs(&self) -> [&Spring; 4] {
        [&self.y, &self.width, &self.shown, &self.tint.share]
    }
}

pub struct Lines {
    lines: Vec<Line>,
    /// How many were missed, once shown.
    missed: Option<usize>,
    /// The last count there were too many lines for, kept while it goes.
    pub(super) count: usize,
    many: Spring,
    slash: Spring,
    rim: Spring,
    tint: Tint,
}

impl Default for Lines {
    fn default() -> Self {
        let share = || Spring::new(0.0, SHAPE_SPRING, 0.002);
        Self {
            lines: Vec::new(),
            missed: None,
            count: 0,
            many: share(),
            slash: share(),
            rim: share(),
            tint: Tint::new(OVERLAY1),
        }
    }
}

impl Lines {
    pub fn show(&mut self, state: &State, animate: bool) {
        let missed = state.missed.len();
        let marks = marks(state);
        let critical = state.missed.iter().any(|item| item.critical);
        let animate = animate && self.missed.is_some();
        let stays = animate && self.missed.is_some_and(|was| (was == 0) == (missed == 0));
        self.missed = Some(missed);

        let wanted: Vec<(Key, u32)> = if missed == 0 {
            (0..REST.len())
                .map(|index| (Key::Rest(index), SURFACE2))
                .collect()
        } else {
            marks
                .into_iter()
                .map(|(id, color)| (Key::Missed(id), color))
                .collect()
        };
        if stays {
            for line in &mut self.lines {
                if !wanted.iter().any(|(key, _)| *key == line.key) {
                    line.shown.retarget(0.0, SHAPE_SPRING);
                }
            }
        } else {
            self.lines.clear();
        }
        for ((key, color), place) in wanted.into_iter().zip(layout(missed)) {
            let index = self
                .lines
                .iter()
                .position(|line| line.key == key)
                .unwrap_or_else(|| {
                    self.lines.push(Line::new(key, place, color));
                    self.lines.len() - 1
                });
            let line = &mut self.lines[index];
            aim(&mut line.y, place.0, stays);
            aim(&mut line.width, place.1, stays);
            aim(&mut line.shown, 1.0, stays);
            line.tint.aim(color, stays);
        }

        let many = missed > MOST;
        if many {
            self.count = missed;
        }
        let share = |on: bool| if on { 1.0 } else { 0.0 };
        aim(&mut self.many, share(many), stays);
        aim(&mut self.slash, share(state.dnd), animate);
        aim(&mut self.rim, share(critical), stays);
        let color = if critical {
            CRITICAL
        } else if state.dnd {
            OVERLAY1
        } else {
            ACCENT
        };
        self.tint.aim(color, stays);
    }

    /// How far the count beside the lines has come in.
    pub fn many(&self) -> f32 {
        at(&self.many).clamp(0.0, 1.0)
    }

    pub fn rim(&self) -> f32 {
        at(&self.rim).clamp(0.0, 1.0)
    }

    pub fn color(&self) -> u32 {
        self.tint.color()
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        for line in &mut self.lines {
            for spring in [
                &mut line.y,
                &mut line.width,
                &mut line.shown,
                &mut line.tint.share,
            ] {
                spring.advance(dt, now);
            }
        }
        for spring in [
            &mut self.many,
            &mut self.slash,
            &mut self.rim,
            &mut self.tint.share,
        ] {
            spring.advance(dt, now);
        }
        self.lines
            .retain(|line| line.shown.target() > 0.0 || !line.shown.is_settled());
    }

    pub fn is_settled(&self) -> bool {
        self.lines
            .iter()
            .flat_map(Line::springs)
            .chain([&self.many, &self.slash, &self.rim, &self.tint.share])
            .all(Spring::is_settled)
    }

    pub fn drawing(&self) -> Drawing {
        let slash = at(&self.slash).clamp(0.0, 1.0);
        let round = THICK / 2.0;
        let mut shapes: Vec<Shape> = self
            .lines
            .iter()
            .flat_map(|line| {
                let y = at(&line.y) + round;
                let (color, opacity) = (line.tint.color(), at(&line.shown).clamp(0.0, 1.0));
                pieces(y, at(&line.width), slash)
                    .into_iter()
                    .map(move |(left, right)| {
                        let middle = (left + right) / 2.0;
                        Shape::Line {
                            from: ((left + round).min(middle), y),
                            to: ((right - round).max(middle), y),
                            width: THICK,
                            color,
                            opacity,
                        }
                    })
            })
            .collect();
        if slash > 0.01 {
            let end = SLASH_FROM + SLASH_REACH * slash;
            shapes.push(Shape::Line {
                from: (SLASH_FROM, SLASH_FROM),
                to: (end, end),
                width: SLASH_W,
                color: OVERLAY1,
                opacity: slash,
            });
        }
        Drawing { side: BOX, shapes }
    }
}

#[cfg(test)]
#[path = "lines_test.rs"]
mod tests;
