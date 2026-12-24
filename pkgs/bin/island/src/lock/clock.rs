//! The time and the date, as they grow from the bar's into the lock's: the time turning as figures
//! do everywhere, and the date with the words the bar leaves out.

use std::time::{Duration, Instant};

use chrono::{DateTime, Local};

use super::pen::{Anchor, Pen, Spot, made_in};
use crate::{
    components::figures::{self, Figures},
    gpu::Sprite,
    math::mix,
    panel::SharedString,
};

/// Their sizes on a screen 900 tall.
pub const CLOCK: f32 = 170.0;
pub const DATE: f32 = 26.0;
const WEIGHT: f32 = 400.0;
/// How much closer than usual the figures stand, of their size.
const TIGHT: f32 = 0.02;

pub struct Clock {
    figures: Figures,
    /// Alternating what the bar shows too and what it leaves out.
    date: [String; 4],
    minute: i64,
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
            figures: Figures::new("".into()),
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
        match now {
            Some(now) => {
                let rises = figures::rises(self.figures.text(), &text);
                self.figures.turn(&text.into(), rises, now);
            }
            None => self.figures = Figures::new(text.into()),
        }
        true
    }

    /// How long until it shows another minute.
    pub fn next(time: &DateTime<Local>) -> Duration {
        let into = time.timestamp_millis().rem_euclid(60_000);
        Duration::from_millis(60_000 - into.unsigned_abs())
    }

    pub fn turning(&self, now: Instant) -> bool {
        self.figures.turning(now)
    }

    /// The time round `spot`, `size` big at its full, `p` of the way from the bar's weight to the
    /// lock's.
    pub fn draw(
        &self,
        (size, from): (f32, f32),
        p: f32,
        spot: Spot,
        paint: [f32; 4],
        now: Instant,
        pen: &mut Pen<'_>,
    ) {
        let weight = mix(from, WEIGHT, p);
        let nearest = made_in(weight);
        let tight = TIGHT * size * p;
        // The middle of each figure of a text, from the middle of the text.
        let middles: Vec<(SharedString, Vec<f32>)> = self
            .figures
            .texts()
            .into_iter()
            .map(|text| {
                let widths: Vec<f32> = text
                    .chars()
                    .map(|glyph| pen.width(glyph.encode_utf8(&mut [0; 4]), size, nearest) - tight)
                    .collect();
                let mut x = -widths.iter().sum::<f32>() / 2.0;
                let middles = widths
                    .iter()
                    .map(|width| {
                        let middle = x + (width + tight) / 2.0;
                        x += width;
                        middle
                    })
                    .collect();
                (text, middles)
            })
            .collect();
        let places = self.figures.places(now, |text, at| {
            middles
                .iter()
                .find(|(known, _)| known == text)
                .and_then(|(_, middles)| middles.get(at).copied())
                .unwrap_or_default()
        });
        for piece in self.figures.pieces(now) {
            let Some(glyph) = piece.text.chars().nth(piece.at) else {
                continue;
            };
            let figure_spot = Spot {
                at: (
                    spot.at.0 + places[piece.cell] * spot.by,
                    spot.at.1 + piece.off * size * spot.by,
                ),
                blur: 0.0,
                still: spot.still && piece.strength == 1.0,
                ..spot
            };
            pen.text(
                glyph.encode_utf8(&mut [0; 4]),
                (size, weight),
                Anchor::Centre,
                figure_spot,
                paint.map(|channel| channel * piece.strength),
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
