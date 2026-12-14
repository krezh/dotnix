//! The time and the date, as they grow from the bar's into the lock's: each figure by itself, so a
//! new one can rise into its place, and the date with the words the bar leaves out.

use std::time::{Duration, Instant};

use chrono::{DateTime, Local};

use super::pen::{Anchor, Pen, Spot, made_in};
use crate::{
    gpu::Sprite,
    math::{bezier, mix},
};

/// Their sizes on a screen 900 tall.
pub const CLOCK: f32 = 170.0;
pub const DATE: f32 = 26.0;
const WEIGHT: f32 = 400.0;
/// How much closer than usual the figures stand, of their size.
const TIGHT: f32 = 0.02;

const TURNING: Duration = Duration::from_millis(420);
/// How far below its place a new figure starts, of its size, and how blurred.
const RISES: f32 = 0.18;
const BLURRED: f32 = 6.0;

struct Figure {
    glyph: char,
    since: Option<Instant>,
}

pub struct Clock {
    figures: Vec<Figure>,
    /// Alternating what the bar shows too and what it leaves out.
    date: [String; 4],
    minute: i64,
}

/// How a new figure rises.
fn eased(t: f32) -> f32 {
    bezier([0.2, 0.8, 0.2, 1.0], t)
}

/// `Wed`, `nesday,`, ` 16` and ` December`.
fn words(now: &DateTime<Local>) -> [String; 4] {
    let day = now.format("%A").to_string();
    let short = now.format("%a").to_string();
    let rest = day.strip_prefix(&short).unwrap_or_default().to_owned();
    [
        short,
        format!("{rest},"),
        now.format(" %-d").to_string(),
        now.format(" %B").to_string(),
    ]
}

impl Clock {
    pub fn new() -> Self {
        let mut clock = Self {
            figures: Vec::new(),
            date: Default::default(),
            minute: i64::MIN,
        };
        clock.tick(&Local::now(), None);
        clock
    }

    /// Shows `time`, turning the figures that changed from `now` on; whether any did.
    pub fn tick(&mut self, time: &DateTime<Local>, now: Option<Instant>) -> bool {
        let minute = time.timestamp().div_euclid(60);
        if minute == self.minute {
            return false;
        }
        self.minute = minute;
        self.date = words(time);
        let text = time.format("%H:%M").to_string();
        for (index, glyph) in text.chars().enumerate() {
            match self.figures.get_mut(index) {
                Some(figure) if figure.glyph == glyph => {}
                Some(figure) => {
                    *figure = Figure { glyph, since: now };
                }
                None => self.figures.push(Figure { glyph, since: None }),
            }
        }
        true
    }

    /// How long until it shows another minute.
    pub fn next(time: &DateTime<Local>) -> Duration {
        let into = time.timestamp_millis().rem_euclid(60_000);
        Duration::from_millis(60_000 - into.unsigned_abs())
    }

    pub fn turning(&self, now: Instant) -> bool {
        self.figures.iter().any(|figure| {
            figure
                .since
                .is_some_and(|since| now.saturating_duration_since(since) < TURNING)
        })
    }

    /// The time round `spot`, `size` big at its full, `p` of the way from the bar's weight to the
    /// lock's.
    pub fn draw(
        &self,
        (size, from): (f32, f32),
        p: f32,
        spot: Spot,
        paint: [f32; 4],
        (k, now): (f32, Instant),
        pen: &mut Pen<'_>,
    ) {
        let weight = mix(from, WEIGHT, p);
        let nearest = made_in(weight);
        let tight = TIGHT * size * p;
        let widths: Vec<f32> = self
            .figures
            .iter()
            .map(|figure| {
                let mut text = [0; 4];
                pen.width(figure.glyph.encode_utf8(&mut text), size, nearest) - tight
            })
            .collect();
        let mut x = spot.at.0 - widths.iter().sum::<f32>() * spot.by / 2.0;
        for (figure, width) in self.figures.iter().zip(widths) {
            let middle = x + (width + tight) * spot.by / 2.0;
            x += width * spot.by;
            let turned = figure.since.map_or(1.0, |since| {
                let gone = now.saturating_duration_since(since).as_secs_f32();
                (gone / TURNING.as_secs_f32()).min(1.0)
            });
            let come = eased(turned);
            let figure_spot = Spot {
                at: (middle, spot.at.1 + (1.0 - come) * RISES * size * spot.by),
                blur: (1.0 - come) * BLURRED * k * spot.by,
                still: spot.still && come == 1.0,
                ..spot
            };
            pen.text(
                figure.glyph.encode_utf8(&mut [0; 4]),
                (size, weight),
                Anchor::Centre,
                figure_spot,
                paint.map(|channel| channel * come),
            );
        }
    }

    /// The date round `spot`, the words the bar leaves out `p` of the way in.
    pub fn draw_date(
        &self,
        (size, from): (f32, f32),
        p: f32,
        spot: Spot,
        paint: [f32; 4],
        pen: &mut Pen<'_>,
    ) {
        let weight = mix(from, WEIGHT, p);
        let nearest = made_in(weight);
        let widths: [f32; 4] =
            std::array::from_fn(|index| pen.width(&self.date[index], size, nearest) * spot.by);
        let shown = |index: usize| if index % 2 == 1 { p } else { 1.0 };
        let total: f32 = widths
            .iter()
            .enumerate()
            .map(|(index, width)| width * shown(index))
            .sum();
        let mut x = spot.at.0 - total / 2.0;
        for (index, text) in self.date.iter().enumerate() {
            let wide = widths[index] * shown(index);
            let first = pen.out.len();
            pen.text(
                text,
                (size, weight),
                Anchor::Left,
                Spot {
                    at: (x, spot.at.1),
                    ..spot
                },
                paint.map(|channel| channel * shown(index)),
            );
            if shown(index) < 1.0 {
                let tall = size * spot.by;
                let clip = [x, spot.at.1 - tall, x + wide, spot.at.1 + tall];
                for sprite in &mut pen.out[first..] {
                    *sprite = Sprite::within(*sprite, clip);
                }
            }
            x += wide;
        }
    }
}

#[cfg(test)]
#[path = "clock_test.rs"]
mod tests;
