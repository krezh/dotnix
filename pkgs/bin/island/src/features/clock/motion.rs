//! How the calendar panel moves: the views sliding past each other, the months sliding and their
//! titles rolling, the picked day's square gliding, the day's events crossing over, an event
//! opening, dots growing in, and calendars rising in and folding away. Every spring is critically
//! damped, so nothing overshoots.

use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};

use chrono::NaiveDate;

use super::state::Source;
use crate::{
    components::{button::FILL_SPRING, search::SELECTION_SPRING},
    spring::{Spring, SpringConfig},
    stage::{CONTENT_IN, SHAPE_SPRING},
};

/// As notification cards fold.
pub const FOLD: SpringConfig = SpringConfig::new(260.0, 32.2, 1.0);
const EPSILON: f32 = 0.001;

fn spring(value: f32, config: SpringConfig) -> Spring {
    Spring::new(value, config, EPSILON)
}

/// A calendar removed in the panel, drawn folding away where it was.
pub struct Leaving {
    pub index: usize,
    pub source: Source,
    pub fold: Spring,
}

pub struct Motion {
    /// 0 shows Events, 1 Calendars.
    pub page: Spring,
    /// Months away from the current one, fractional while sliding.
    pub month: Spring,
    pub column: Spring,
    pub row: Spring,
    /// The picked day's square: shown for any day but today, which is marked anyway.
    pub picked: Spring,
    /// The day's events crossing over, 0 to 1, from `agenda_from`.
    pub agenda: Spring,
    pub agenda_from: Option<NaiveDate>,
    /// 1 when the day picked is later than the one before, -1 when earlier.
    pub agenda_dir: f32,
    /// The opened event's details, 0 folded to 1 open.
    pub open: Spring,
    /// The event closing as another opens or it is clicked again, with its own fold.
    pub closing: Option<(String, Spring)>,
    /// The details' full heights, by event, as measured.
    pub heights: HashMap<String, f32>,
    /// Dots growing in on days that had none.
    pub dots: Spring,
    pub growing: HashSet<NaiveDate>,
    /// Days with dots, as last seen, so new ones can grow in.
    pub marked: Option<HashSet<NaiveDate>>,
    /// Calendars rising in, by key.
    pub rising: HashMap<String, Spring>,
    /// Calendars as last seen, so new ones can rise in.
    pub known: Option<HashSet<String>>,
    pub leaving: Vec<Leaving>,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            page: spring(0.0, SHAPE_SPRING),
            month: spring(0.0, SHAPE_SPRING),
            column: spring(0.0, SELECTION_SPRING),
            row: spring(0.0, SELECTION_SPRING),
            picked: spring(0.0, FILL_SPRING),
            agenda: spring(1.0, CONTENT_IN),
            agenda_from: None,
            agenda_dir: 1.0,
            open: spring(0.0, FOLD),
            closing: None,
            heights: HashMap::new(),
            dots: spring(1.0, FILL_SPRING),
            growing: HashSet::new(),
            marked: None,
            rising: HashMap::new(),
            known: None,
            leaving: Vec::new(),
        }
    }
}

impl Motion {
    pub fn show_page(&mut self, page: f32) {
        self.page.retarget(page, SHAPE_SPRING);
    }

    pub fn to_month(&mut self, offset: i32) {
        self.month.retarget(offset as f32, SHAPE_SPRING);
    }

    /// The square to a cell of the month shown: gliding there, or jumping when `jump`, such as
    /// when the month changes under it.
    pub fn select(&mut self, cell: (f32, f32), shown: bool, jump: bool) {
        if jump || self.picked.value() < 0.01 {
            self.column.reset(cell.0);
            self.row.reset(cell.1);
        } else {
            self.column.retarget(cell.0, SELECTION_SPRING);
            self.row.retarget(cell.1, SELECTION_SPRING);
        }
        self.picked
            .retarget(if shown { 1.0 } else { 0.0 }, FILL_SPRING);
    }

    /// The day's events crossing over from `from`. One still leaving is dropped, so only one
    /// day is ever on its way out.
    pub fn cross(&mut self, from: NaiveDate, to: NaiveDate) {
        if from == to {
            return;
        }
        self.agenda_from = Some(from);
        self.agenda_dir = if to > from { 1.0 } else { -1.0 };
        self.agenda.reset(0.0);
        self.agenda.retarget(1.0, CONTENT_IN);
    }

    /// The event opened before, if any, folds away as `next` opens.
    pub fn open(&mut self, before: Option<String>, next: Option<&str>) {
        if let Some(before) = before
            && Some(before.as_str()) != next
        {
            let mut fold = self.open;
            fold.retarget(0.0, FOLD);
            self.closing = Some((before, fold));
        }
        if next.is_some() {
            self.open.reset(0.0);
            self.open.retarget(1.0, FOLD);
        }
    }

    /// Days with dots now: the new ones grow in, unless this is the first look.
    pub fn marks(&mut self, days: HashSet<NaiveDate>, animate: bool) {
        if let Some(before) = &self.marked
            && animate
        {
            let new: HashSet<NaiveDate> = days.difference(before).copied().collect();
            if !new.is_empty() {
                self.growing = new;
                self.dots.reset(0.0);
                self.dots.retarget(1.0, FILL_SPRING);
            }
        }
        self.marked = Some(days);
    }

    pub fn grow(&self, day: NaiveDate) -> f32 {
        if self.growing.contains(&day) {
            self.dots.value()
        } else {
            1.0
        }
    }

    /// Calendars now: new ones rise in, unless this is the first look.
    pub fn sources(&mut self, keys: HashSet<String>, animate: bool) {
        if let Some(before) = &self.known
            && animate
        {
            for key in keys.difference(before) {
                let mut rise = spring(0.0, CONTENT_IN);
                rise.retarget(1.0, CONTENT_IN);
                self.rising.insert(key.clone(), rise);
            }
        }
        self.leaving
            .retain(|leaving| !keys.contains(&leaving.source.key));
        self.known = Some(keys);
    }

    pub fn rise(&self, key: &str) -> f32 {
        self.rising.get(key).map_or(1.0, Spring::value)
    }

    pub fn remove(&mut self, index: usize, source: Source) {
        let mut fold = spring(1.0, FOLD);
        fold.retarget(0.0, FOLD);
        self.leaving.push(Leaving {
            index,
            source,
            fold,
        });
    }

    /// Everything at rest where it is, such as when the panel closes.
    pub fn settle(&mut self, offset: i32, page: f32) {
        self.page.reset(page);
        self.month.reset(offset as f32);
        self.picked.reset(0.0);
        self.agenda.reset(1.0);
        self.agenda_from = None;
        self.open.reset(0.0);
        self.closing = None;
        self.dots.reset(1.0);
        self.growing.clear();
        self.rising.clear();
        self.leaving.clear();
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        for spring in [
            &mut self.page,
            &mut self.month,
            &mut self.column,
            &mut self.row,
            &mut self.picked,
            &mut self.agenda,
            &mut self.open,
            &mut self.dots,
        ] {
            spring.advance(dt, now);
        }
        if self.agenda.is_settled() {
            self.agenda_from = None;
        }
        if let Some((_, fold)) = &mut self.closing {
            fold.advance(dt, now);
            if fold.is_settled() {
                self.closing = None;
            }
        }
        if self.dots.is_settled() {
            self.growing.clear();
        }
        for rise in self.rising.values_mut() {
            rise.advance(dt, now);
        }
        self.rising.retain(|_, rise| !rise.is_settled());
        for leaving in &mut self.leaving {
            leaving.fold.advance(dt, now);
        }
        self.leaving.retain(|leaving| !leaving.fold.is_settled());
    }

    pub fn is_settled(&self) -> bool {
        [
            &self.page,
            &self.month,
            &self.column,
            &self.row,
            &self.picked,
            &self.agenda,
            &self.open,
            &self.dots,
        ]
        .iter()
        .all(|spring| spring.is_settled())
            && self.closing.is_none()
            && self.rising.is_empty()
            && self.leaving.is_empty()
    }
}

#[cfg(test)]
#[path = "motion_test.rs"]
mod tests;
