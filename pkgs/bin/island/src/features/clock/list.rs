//! The events listed beside the month from when a search starts: where each line stands, and the
//! lines gliding there as the list turns from a day's events into what is found and back. What both
//! hold stays, the rest fading in and out round it.

use std::time::{Duration, Instant};

use chrono::NaiveDate;

use super::{holidays, panel::NOTE_H, search::Found, state::Calendar};
use crate::{
    spring::Spring,
    stage::{CONTENT_IN, CONTENT_OUT, SHAPE_SPRING},
    ui::BLOCK_GAP,
};

pub const ROW_H: f32 = 56.0;
/// Between what is found.
const FOUND_GAP: f32 = 8.0;
const CAPTION_H: f32 = 26.0;
/// Over the second caption, past the gap between rows.
const SECTION_GAP: f32 = 2.0;
/// Each line that comes in starts this much after the one before, up to the last to wait.
const STAGGER: Duration = Duration::from_millis(22);
const LAST_STAGGERED: usize = 5;
const EPSILON: f32 = 0.001;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Caption(&'static str),
    /// By its key.
    Event(String),
    Holiday(NaiveDate),
    NoEvents(NaiveDate),
    NothingFound,
}

/// Where a line stands once nothing moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub line: Line,
    pub y: f32,
    /// `None` for the room left.
    pub height: Option<f32>,
    /// The day it is listed under; `None` for one found, which names its own.
    pub day: Option<NaiveDate>,
}

/// The day's events, standing as they do in its own list.
pub fn day(calendar: &Calendar, day: NaiveDate) -> Vec<Spot> {
    let spot = |line, y, height| Spot {
        line,
        y,
        height,
        day: Some(day),
    };
    let mut spots = Vec::new();
    let mut y = 0.0;
    if holidays::has(&calendar.holidays, day) {
        spots.push(spot(Line::Holiday(day), y, Some(NOTE_H)));
        y += NOTE_H + BLOCK_GAP;
    }
    let from = spots.len();
    for event in calendar.on(day) {
        spots.push(spot(Line::Event(event.key.clone()), y, Some(ROW_H)));
        y += ROW_H + BLOCK_GAP;
    }
    if spots.len() == from {
        spots.push(spot(Line::NoEvents(day), y, None));
    }
    spots
}

/// What a search found, those to come over those past.
pub fn found(found: &Found) -> Vec<Spot> {
    let spot = |line, y, height| Spot {
        line,
        y,
        height,
        day: None,
    };
    let mut spots = Vec::new();
    let mut y = 0.0;
    for (caption, keys) in [("Upcoming", &found.upcoming), ("Past", &found.past)] {
        if keys.is_empty() {
            continue;
        }
        spots.push(spot(Line::Caption(caption), y, Some(CAPTION_H)));
        y += CAPTION_H;
        for key in keys {
            spots.push(spot(Line::Event(key.clone()), y, Some(ROW_H)));
            y += ROW_H + FOUND_GAP;
        }
        y += SECTION_GAP;
    }
    if spots.is_empty() {
        spots.push(spot(Line::NothingFound, 0.0, None));
    }
    spots
}

pub struct Row {
    pub line: Line,
    pub height: Option<f32>,
    pub day: Option<NaiveDate>,
    pub y: Spring,
    pub shown: Spring,
    pub leaving: bool,
}

/// Names how far down the day's list is scrolled.
pub fn scroll(day: NaiveDate) -> String {
    format!("calendar-agenda-{day}")
}

#[derive(Default)]
pub struct List {
    /// As [`scroll`] of the day it was first of, so it starts as far down as that was.
    pub scroll: String,
    pub rows: Vec<Row>,
}

impl List {
    /// The lines standing where they are.
    pub fn resting(spots: Vec<Spot>, scroll: String) -> Self {
        Self {
            scroll,
            rows: spots
                .into_iter()
                .map(|spot| Row {
                    line: spot.line,
                    height: spot.height,
                    day: spot.day,
                    y: Spring::new(spot.y, SHAPE_SPRING, EPSILON),
                    shown: Spring::new(1.0, CONTENT_IN, EPSILON),
                    leaving: false,
                })
                .collect(),
        }
    }

    /// The lines head for `spots`, those not among them going.
    pub fn aim(&mut self, spots: Vec<Spot>) {
        let mut before = std::mem::take(&mut self.rows);
        let now = Instant::now();
        let mut new = 0;
        for spot in spots {
            let kept = before.iter().position(|row| row.line == spot.line);
            let row = match kept.map(|at| before.remove(at)) {
                Some(mut row) => {
                    row.y.retarget(spot.y, SHAPE_SPRING);
                    if row.leaving {
                        row.shown.retarget(1.0, CONTENT_IN);
                    }
                    Row {
                        height: spot.height,
                        day: spot.day,
                        leaving: false,
                        ..row
                    }
                }
                None => {
                    let mut shown = Spring::new(0.0, CONTENT_IN, EPSILON);
                    shown.retarget_at(
                        1.0,
                        CONTENT_IN,
                        now + STAGGER * u32::try_from(new).unwrap_or(0),
                    );
                    new = (new + 1).min(LAST_STAGGERED);
                    Row {
                        line: spot.line,
                        height: spot.height,
                        day: spot.day,
                        y: Spring::new(spot.y, SHAPE_SPRING, EPSILON),
                        shown,
                        leaving: false,
                    }
                }
            };
            self.rows.push(row);
        }
        for mut row in before {
            if !row.leaving {
                row.leaving = true;
                row.shown.retarget(0.0, CONTENT_OUT);
            }
            self.rows.push(row);
        }
    }

    /// Where the event is heading.
    pub fn place(&self, key: &str) -> Option<f32> {
        self.rows
            .iter()
            .find(|row| !row.leaving && matches!(&row.line, Line::Event(event) if event == key))
            .map(|row| row.y.target())
    }

    /// How tall it is, with room for what is still on its way out or down, so a scrolled list can
    /// glide back up as it gets shorter.
    pub fn height(&self) -> f32 {
        self.rows
            .iter()
            .map(|row| row.y.value().max(row.y.target()) + row.height.unwrap_or(0.0))
            .fold(0.0, f32::max)
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        for row in &mut self.rows {
            row.y.advance(dt, now);
            row.shown.advance(dt, now);
        }
        self.rows
            .retain(|row| !(row.leaving && row.shown.is_settled()));
    }

    pub fn is_settled(&self) -> bool {
        self.rows
            .iter()
            .all(|row| row.y.is_settled() && row.shown.is_settled())
    }
}

#[cfg(test)]
#[path = "list_test.rs"]
mod tests;
