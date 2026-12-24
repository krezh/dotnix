//! Figures turning into their next: a digit that changed rises into its place as the one before it
//! leaves upward, or both go down when the number falls. One changing again on its way carries on
//! from where it is.

use std::time::{Duration, Instant};

use super::motion::shared;
use crate::{math::bezier, panel::SharedString};

pub const TURNING: Duration = Duration::from_millis(420);
/// How little a digit changing again and again takes, and how much of the time since its last
/// change, so it can be read in between.
const SHORTEST: Duration = Duration::from_millis(120);
const OF_THE_GAP: f32 = 1.3;
/// How far from its place a digit starts and ends, of its size.
const TRAVEL: f32 = 0.45;
/// A text whose share in where things stand is less than this no longer counts.
const FAINT: f32 = 0.002;

/// What sets off at once and lands softly.
fn eased(t: f32) -> f32 {
    bezier([0.2, 0.8, 0.2, 1.0], t)
}

#[derive(Clone, Copy)]
struct Course {
    since: Instant,
    lasts: Duration,
}

impl Course {
    /// From `now` on, quicker the sooner it follows `last`.
    fn after(last: Option<Self>, now: Instant) -> Self {
        let lasts = last.map_or(TURNING, |last| {
            now.saturating_duration_since(last.since)
                .mul_f32(OF_THE_GAP)
                .clamp(SHORTEST, TURNING)
        });
        Self { since: now, lasts }
    }

    fn progress(&self, now: Instant) -> f32 {
        let gone = now.saturating_duration_since(self.since);
        eased(gone.as_secs_f32() / self.lasts.as_secs_f32())
    }

    fn done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since) >= self.lasts
    }
}

/// A digit on its way out, as it was when it was replaced.
#[derive(Clone)]
struct Leaving {
    text: SharedString,
    at: usize,
    course: Course,
    way: f32,
    off: f32,
    strength: f32,
}

#[derive(Clone, Default)]
struct Cell {
    glyph: Option<char>,
    course: Option<Course>,
    /// 1 coming from below, -1 from above.
    way: f32,
    leaving: Vec<Leaving>,
}

impl Cell {
    fn progress(&self, now: Instant) -> f32 {
        self.course.map_or(1.0, |course| course.progress(now))
    }

    fn done(&self, now: Instant) -> bool {
        self.course.is_none_or(|course| course.done(now))
    }
}

/// A text that counts in where the cells stand, by `share`, and which of its characters each cell
/// shows, or would come before.
#[derive(Clone)]
struct Stand {
    text: SharedString,
    share: f32,
    at: Vec<usize>,
}

/// A character to draw: the one `at` in `text`, in `cell`, `off` below its place in shares of its
/// size.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub cell: usize,
    pub text: SharedString,
    pub at: usize,
    pub off: f32,
    pub strength: f32,
}

#[derive(Clone)]
pub struct Figures {
    text: SharedString,
    course: Option<Course>,
    was: Vec<Stand>,
    cells: Vec<Cell>,
}

impl Figures {
    pub fn new(text: SharedString) -> Self {
        let cells = text
            .chars()
            .map(|glyph| Cell {
                glyph: Some(glyph),
                ..Cell::default()
            })
            .collect();
        Self {
            text,
            course: None,
            was: Vec::new(),
            cells,
        }
    }

    pub fn text(&self) -> &SharedString {
        &self.text
    }

    pub fn turning(&self, now: Instant) -> bool {
        self.course
            .is_some_and(|course| now.saturating_duration_since(course.since) < TURNING)
    }

    /// Every text a piece or a place may be asked of.
    pub fn texts(&self) -> Vec<SharedString> {
        let mut texts = vec![self.text.clone()];
        let left = self
            .cells
            .iter()
            .flat_map(|cell| cell.leaving.iter().map(|leaving| &leaving.text));
        for text in self.was.iter().map(|stand| &stand.text).chain(left) {
            if !texts.contains(text) {
                texts.push(text.clone());
            }
        }
        texts
    }

    /// Which character of the text each cell shows, or would come before.
    fn at(&self) -> Vec<usize> {
        let mut next = 0;
        self.cells
            .iter()
            .map(|cell| {
                let at = next;
                next += usize::from(cell.glyph.is_some());
                at
            })
            .collect()
    }

    fn progress(&self, now: Instant) -> f32 {
        self.course.map_or(1.0, |course| course.progress(now))
    }

    /// Drops the cells that hold nothing any more.
    fn tidy(&mut self, now: Instant) {
        for cell in &mut self.cells {
            cell.leaving.retain(|leaving| !leaving.course.done(now));
        }
        let keep: Vec<bool> = self
            .cells
            .iter()
            .map(|cell| cell.glyph.is_some() || !cell.leaving.is_empty() || !cell.done(now))
            .collect();
        let mut kept = keep.iter();
        self.cells.retain(|_| *kept.next().unwrap_or(&true));
        for stand in &mut self.was {
            let mut kept = keep.iter();
            stand.at.retain(|_| *kept.next().unwrap_or(&true));
        }
    }

    /// The text it stood by joins those it came from, each counting as much as it does now.
    fn leave_behind(&mut self, now: Instant) {
        let share = self.progress(now);
        for stand in &mut self.was {
            stand.share *= 1.0 - share;
        }
        let faint: f32 = self
            .was
            .iter()
            .map(|stand| stand.share)
            .filter(|share| *share < FAINT)
            .sum();
        self.was.retain(|stand| stand.share >= FAINT);
        self.was.push(Stand {
            text: self.text.clone(),
            share: share + faint,
            at: self.at(),
        });
    }

    /// Turns into `text`, its digits coming from below when it `rises`.
    pub fn turn(&mut self, text: &SharedString, rises: bool, now: Instant) {
        if self.text == *text {
            return;
        }
        self.tidy(now);
        self.leave_behind(now);
        let (start, end) = shared(&self.text, text);
        let first = self.text[..start].chars().count();
        let gone = self.text[start..self.text.len() - end].chars().count();
        let come: Vec<char> = text[start..text.len() - end].chars().collect();
        let at = self.at();
        let from = (0..self.cells.len())
            .find(|&cell| at[cell] == first && self.cells[cell].glyph.is_some())
            .unwrap_or(self.cells.len());
        for _ in gone..come.len() {
            self.cells.insert(from, Cell::default());
            for stand in &mut self.was {
                let before = stand.at.get(from).copied();
                let before = before.unwrap_or_else(|| stand.text.chars().count());
                stand.at.insert(from, before);
            }
        }
        // The last of what came goes where the last of what went was, as numbers line up.
        let added = come.len().saturating_sub(gone);
        let mut changing: Vec<usize> = (from..from + added).collect();
        changing.extend(
            (from + added..self.cells.len())
                .filter(|&cell| self.cells[cell].glyph.is_some())
                .take(gone),
        );
        let short = changing.len().saturating_sub(come.len());
        let way = if rises { 1.0 } else { -1.0 };
        let was = self.was.last().map(|stand| stand.at.clone());
        for (index, cell) in changing.into_iter().enumerate() {
            let glyph = index
                .checked_sub(short)
                .and_then(|index| come.get(index).copied());
            let old = &mut self.cells[cell];
            if old.glyph == glyph {
                continue;
            }
            let course = Course::after(old.course, now);
            let strength = old.progress(now);
            if old.glyph.is_some() {
                old.leaving.push(Leaving {
                    text: self.text.clone(),
                    at: was.as_ref().map_or(0, |at| at[cell]),
                    course,
                    way,
                    off: (1.0 - strength) * old.way * TRAVEL,
                    strength,
                });
            }
            old.glyph = glyph;
            old.way = way;
            old.course = Some(course);
        }
        self.course = Some(Course::after(self.course, now));
        self.text = text.clone();
    }

    /// What to draw, those leaving before what replaces them.
    pub fn pieces(&self, now: Instant) -> Vec<Piece> {
        let mut pieces = Vec::with_capacity(self.cells.len());
        for ((index, cell), at) in self.cells.iter().enumerate().zip(self.at()) {
            for leaving in &cell.leaving {
                let gone = leaving.course.progress(now);
                if gone >= 1.0 {
                    continue;
                }
                pieces.push(Piece {
                    cell: index,
                    text: leaving.text.clone(),
                    at: leaving.at,
                    off: leaving.off * (1.0 - gone) - leaving.way * TRAVEL * gone,
                    strength: leaving.strength * (1.0 - gone),
                });
            }
            if cell.glyph.is_some() {
                let come = cell.progress(now);
                pieces.push(Piece {
                    cell: index,
                    text: self.text.clone(),
                    at,
                    off: (1.0 - come) * cell.way * TRAVEL,
                    strength: come,
                });
            }
        }
        pieces
    }

    /// Where each cell stands between the texts it came from and the one it shows, `of` saying
    /// where a character of a text is.
    pub fn places(&self, now: Instant, of: impl Fn(&str, usize) -> f32) -> Vec<f32> {
        let share = self.progress(now);
        self.at()
            .into_iter()
            .enumerate()
            .map(|(cell, at)| {
                let to = of(&self.text, at);
                let from: f32 = self
                    .was
                    .iter()
                    .map(|stand| stand.share * (of(&stand.text, stand.at[cell]) - to))
                    .sum();
                to + from * (1.0 - share)
            })
            .collect()
    }
}

/// Whether only figures differ between two texts, so they turn rather than fade.
pub fn turns(old: &str, new: &str) -> bool {
    let (start, end) = shared(old, new);
    let gone = &old[start..old.len() - end];
    let come = &new[start..new.len() - end];
    let figure = |glyph: char| glyph.is_ascii_digit() || matches!(glyph, '.' | ',' | ':');
    let digits = |text: &str| text.contains(|glyph: char| glyph.is_ascii_digit());
    digits(old)
        && digits(new)
        && digits(&format!("{gone}{come}"))
        && gone.chars().chain(come.chars()).all(figure)
}

fn numbers(text: &str) -> Vec<f64> {
    text.replace(',', "")
        .split(|glyph: char| !glyph.is_ascii_digit() && glyph != '.')
        .filter_map(|number| number.trim_matches('.').parse().ok())
        .collect()
}

/// Whether the numbers in a text go up from `old` to `new`, as midnight does.
pub fn rises(old: &str, new: &str) -> bool {
    let (from, to) = (numbers(old), numbers(new));
    let midnight = from.starts_with(&[23.0, 59.0]) && to.starts_with(&[0.0, 0.0]);
    let below_nothing = old.trim_start().starts_with(['-', '−'])
        && new.trim_start().starts_with(['-', '−']);
    midnight || (to >= from) != below_nothing
}

#[cfg(test)]
#[path = "figures_test.rs"]
mod tests;
