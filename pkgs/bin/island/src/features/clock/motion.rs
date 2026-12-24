//! How the calendar panel moves: the views sliding past each other, the months sliding and their
//! titles rolling, the picked day's square gliding, the day's events crossing over, an event's
//! row growing into its view, dots growing in, and calendars coming in, opening in place and folding
//! away. Every
//! spring of its own is critically damped, so nothing overshoots.

use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};

use chrono::NaiveDate;

use super::{holidays::Country, list::List, soon::Soon, state::Source};
use crate::{
    components::{button::FILL_SPRING, search::SELECTION_SPRING},
    panel::Seek,
    spring::{Spring, SpringConfig},
    stage::{CONTENT_IN, CONTENT_OUT, GROW_SPRING, SHAPE_SPRING},
};

/// As notification cards fold.
pub const FOLD: SpringConfig = SpringConfig::new(260.0, 32.2, 1.0);
const EPSILON: f32 = 0.001;

fn spring(value: f32, config: SpringConfig) -> Spring {
    Spring::new(value, config, EPSILON)
}

/// What was removed in the panel.
pub enum Gone {
    Calendar(Source),
    Country(Country),
}

impl Gone {
    fn key(&self) -> String {
        match self {
            Gone::Calendar(source) => source.key.clone(),
            Gone::Country(country) => country.key(),
        }
    }
}

/// A row removed in the panel, drawn folding away where it was.
pub struct Leaving {
    pub index: usize,
    pub gone: Gone,
    pub fold: Spring,
}

/// The lit glass under the event the keys are on.
pub struct Light {
    pub y: Spring,
    pub shown: Spring,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            y: spring(0.0, SELECTION_SPRING),
            shown: spring(0.0, CONTENT_IN),
        }
    }
}

impl Light {
    /// Glides there, or comes up there when it is out.
    pub fn aim(&mut self, y: f32) {
        if self.shown.target() == 0.0 {
            self.y.reset(y);
            self.shown.retarget(1.0, CONTENT_IN);
        } else {
            self.y.retarget(y, SELECTION_SPRING);
        }
    }

    pub fn out(&mut self) {
        self.shown.retarget(0.0, CONTENT_OUT);
    }
}

/// The list scrolling on its own. Only the drawing knows how far down it is, so each frame it is
/// told how much of the rest of the way to go.
pub struct Seeking {
    to: f32,
    way: Spring,
    share: f32,
    /// A frame was drawn where it ends.
    done: bool,
}

impl Seeking {
    fn new(to: f32) -> Self {
        let mut way = spring(0.0, SHAPE_SPRING);
        way.retarget(1.0, SHAPE_SPRING);
        Self {
            to,
            way,
            share: 0.0,
            done: false,
        }
    }

    pub fn now(&self) -> Seek {
        Seek {
            to: self.to,
            share: self.share,
        }
    }

    fn advance(&mut self, dt: f32, now: Instant) {
        let before = self.way.value();
        self.done = self.way.is_settled();
        self.way.advance(dt, now);
        self.share = if self.way.is_settled() {
            1.0
        } else {
            (self.way.value() - before) / (1.0 - before).max(EPSILON)
        };
    }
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
    /// Counts the days crossed over to, so a day's name keeps what it is drawn as.
    pub turn: u64,
    /// The list of events since it was last searched, its lines gliding; until then a day's own.
    pub list: Option<List>,
    /// That of the day leaving, if it had one.
    pub passed: Option<List>,
    pub glass: Light,
    pub seek: Option<Seeking>,
    /// The event the bar counts down to coming and going, and what it said last.
    pub soon: Spring,
    /// The room it takes in the bar.
    pub soon_room: Spring,
    pub said: Option<Soon>,
    /// An event's view grown out of its row, 0 to 1.
    pub open: Spring,
    /// The event shrinking back into its row.
    pub closing: Option<String>,
    /// Dots growing in on days that had none, or going from those left without, by day.
    pub dots: HashMap<NaiveDate, Spring>,
    /// Days with dots, as last seen, so new ones can grow in.
    pub marked: Option<HashSet<NaiveDate>>,
    /// Rows opening in place or closing, and the cards that add to them, by key.
    pub unfolding: HashMap<String, Spring>,
    /// Calendars and countries rising in, by key.
    pub rising: HashMap<String, Spring>,
    /// Calendars and countries as last seen, so new ones can rise in.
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
            turn: 0,
            list: None,
            passed: None,
            glass: Light::default(),
            seek: None,
            soon: spring(0.0, CONTENT_IN),
            soon_room: spring(0.0, SHAPE_SPRING),
            said: None,
            open: spring(0.0, GROW_SPRING),
            closing: None,
            dots: HashMap::new(),
            marked: None,
            unfolding: HashMap::new(),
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
        self.passed = self.list.take();
        self.turn += 1;
        self.agenda_from = Some(from);
        self.agenda_dir = if to > from { 1.0 } else { -1.0 };
        self.agenda.reset(0.0);
        self.agenda.retarget(1.0, CONTENT_IN);
    }

    /// The event `key` grows out of its row, from where it is when it was on its way back there.
    pub fn grow_event(&mut self, key: &str) {
        if self.closing.take().as_deref() != Some(key) {
            self.open.reset(0.0);
        }
        self.open.retarget(1.0, GROW_SPRING);
    }

    /// The event `key` shrinks back into its row.
    pub fn shrink_event(&mut self, key: String) {
        self.closing = Some(key);
        self.open.retarget(0.0, GROW_SPRING);
    }

    /// No event open, or on its way.
    pub fn drop_event(&mut self) {
        self.closing = None;
        self.open.reset(0.0);
    }

    /// The month `offset` away and an event open on it, with nothing still on its way.
    pub fn land(&mut self, offset: i32) {
        self.month.reset(offset as f32);
        self.agenda.reset(1.0);
        self.agenda_from = None;
        self.unsearched();
        self.closing = None;
        self.open.reset(1.0);
    }

    /// Days with dots now: the new ones grow in and those gone shrink away, unless this is the first
    /// look.
    pub fn marks(&mut self, days: HashSet<NaiveDate>, animate: bool) {
        if let Some(before) = &self.marked
            && animate
        {
            let changed = days
                .difference(before)
                .map(|day| (*day, 1.0))
                .chain(before.difference(&days).map(|day| (*day, 0.0)));
            for (day, to) in changed {
                self.dots
                    .entry(day)
                    .or_insert_with(|| spring(1.0 - to, FILL_SPRING))
                    .retarget(to, FILL_SPRING);
            }
        }
        self.marked = Some(days);
    }

    pub fn grow(&self, day: NaiveDate) -> f32 {
        self.dots.get(&day).map_or(1.0, Spring::value)
    }

    /// Whether the day's dots are on their way out.
    pub fn fading(&self, day: NaiveDate) -> bool {
        self.dots.get(&day).is_some_and(|dots| dots.target() == 0.0)
    }

    /// The list scrolls to `to`, from where it is.
    pub fn seek(&mut self, to: f32) {
        self.seek = Some(Seeking::new(to));
    }

    /// What the bar counts down to now, coming in or going, unless this is the first look.
    pub fn soon(&mut self, soon: Option<Soon>, animate: bool) {
        let (to, config) = if soon.is_some() {
            (1.0, CONTENT_IN)
        } else {
            (0.0, CONTENT_OUT)
        };
        if !animate {
            self.soon.reset(to);
            self.soon_room.reset(to);
        } else if self.soon.target() != to {
            self.soon.retarget(to, config);
            self.soon_room.retarget(to, SHAPE_SPRING);
        }
        if soon.is_some() {
            self.said = soon;
        }
    }

    /// Calendars and countries now: new ones rise in, unless this is the first look.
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
            .retain(|leaving| !keys.contains(&leaving.gone.key()));
        self.known = Some(keys);
    }

    pub fn rise(&self, key: &str) -> f32 {
        self.rising.get(key).map_or(1.0, Spring::value)
    }

    /// `key` opens or closes, from as far as it is.
    pub fn unfold(&mut self, key: &str, open: bool) {
        let to = if open { 1.0 } else { 0.0 };
        self.unfolding
            .entry(key.to_owned())
            .or_insert_with(|| spring(1.0 - to, FOLD))
            .retarget(to, FOLD);
    }

    /// How far open `key` is, `open` being where it rests.
    pub fn unfolded(&self, key: &str, open: bool) -> f32 {
        self.unfolding
            .get(key)
            .map_or(if open { 1.0 } else { 0.0 }, Spring::value)
    }

    pub fn remove(&mut self, index: usize, gone: Gone) {
        let mut fold = spring(1.0, FOLD);
        fold.retarget(0.0, FOLD);
        self.leaving.push(Leaving { index, gone, fold });
    }

    /// The day's own list, with nothing left of a search.
    fn unsearched(&mut self) {
        self.list = None;
        self.passed = None;
        self.glass = Light::default();
        self.seek = None;
        self.marked = None;
        self.dots.clear();
    }

    /// Everything at rest where it is, such as when the panel closes.
    pub fn settle(&mut self, offset: i32, page: f32) {
        self.page.reset(page);
        self.month.reset(offset as f32);
        self.picked.reset(0.0);
        self.agenda.reset(1.0);
        self.agenda_from = None;
        self.drop_event();
        self.unsearched();
        self.unfolding.clear();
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
            &mut self.glass.y,
            &mut self.glass.shown,
            &mut self.soon,
            &mut self.soon_room,
        ] {
            spring.advance(dt, now);
        }
        if self.agenda.is_settled() {
            self.agenda_from = None;
            self.passed = None;
        }
        for list in self.list.iter_mut().chain(&mut self.passed) {
            list.advance(dt, now);
        }
        if let Some(seek) = &mut self.seek {
            seek.advance(dt, now);
        }
        self.seek.take_if(|seek| seek.done);
        if self.open.is_settled() {
            self.closing = None;
        }
        for dots in self.dots.values_mut() {
            dots.advance(dt, now);
        }
        self.dots.retain(|_, dots| !dots.is_settled());
        for rise in self.rising.values_mut() {
            rise.advance(dt, now);
        }
        self.rising.retain(|_, rise| !rise.is_settled());
        for unfold in self.unfolding.values_mut() {
            unfold.advance(dt, now);
        }
        self.unfolding.retain(|_, unfold| !unfold.is_settled());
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
            &self.glass.y,
            &self.glass.shown,
            &self.soon,
            &self.soon_room,
        ]
        .iter()
        .all(|spring| spring.is_settled())
            && self.closing.is_none()
            && self.seek.is_none()
            && self.dots.is_empty()
            && self.list.iter().chain(&self.passed).all(List::is_settled)
            && self.unfolding.is_empty()
            && self.rising.is_empty()
            && self.leaving.is_empty()
    }
}

#[cfg(test)]
#[path = "motion_test.rs"]
mod tests;
