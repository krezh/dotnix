//! Each island's own part of the calendar panel: the month shown, the day picked, the event
//! opened, which view shows, and the calendar being added.

use std::{collections::HashSet, time::Instant};

use chrono::{Datelike, Days, Local, Months, NaiveDate, Weekday};

use super::{agenda, motion::Motion, state::State};
use crate::palette;
use crate::{
    components::measure::Measure,
    features,
    ui::{BLOCK_GAP, HEADER_GAP, HEADER_H, INSET},
};

pub const WIDTH: f32 = 760.0;
/// What the month and the day's events stand in.
pub const BODY_H: f32 = 340.0;
const STRIP_H: f32 = crate::components::tabs::STRIP_H;
pub const HEIGHT: f32 = 2.0 * INSET + HEADER_H + HEADER_GAP + STRIP_H + BLOCK_GAP + BODY_H;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Events,
    Calendars,
}

/// Which dropdown is open: a calendar's color by its key, the new calendar's, or the reminder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Open {
    Color(String),
    NewColor,
    Reminder,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Field {
    #[default]
    None,
    Link,
    Name,
}

pub struct View {
    pub page: Page,
    /// Months away from the current one.
    pub offset: i32,
    /// `None` for today.
    pub picked: Option<NaiveDate>,
    /// An event's key.
    pub opened: Option<String>,
    pub open: Option<Open>,
    pub link: String,
    pub name: String,
    pub color: Option<&'static str>,
    pub field: Field,
    /// The last pasted text taken, by its number.
    pub pasted: u64,
    /// Calendars added, as the state last said, so the fields clear once one more is.
    pub added: u64,
    pub week_start: Weekday,
    /// What the opened and closing events hold under their titles, for measuring: the
    /// description and whether there are buttons.
    pub details: Vec<(String, Option<String>, bool)>,
    pub motion: Motion,
}

impl Default for View {
    fn default() -> Self {
        Self {
            page: Page::Events,
            offset: 0,
            picked: None,
            opened: None,
            open: None,
            link: String::new(),
            name: String::new(),
            color: None,
            field: Field::None,
            pasted: 0,
            added: 0,
            week_start: Weekday::Mon,
            details: Vec::new(),
            motion: Motion::default(),
        }
    }
}

/// The first day of the month `offset` months away from this one.
pub fn first_of(offset: i32) -> NaiveDate {
    let today = View::today();
    let first = today.with_day(1).unwrap_or(today);
    if offset >= 0 {
        first.checked_add_months(Months::new(offset.unsigned_abs()))
    } else {
        first.checked_sub_months(Months::new(offset.unsigned_abs()))
    }
    .unwrap_or(first)
}

/// Where `day` sits in the grid of the month `offset` months away: its column and row.
pub fn cell(day: NaiveDate, offset: i32, week_start: Weekday) -> Option<(f32, f32)> {
    let first = first_of(offset);
    let back = (7 + first.weekday().num_days_from_monday() - week_start.num_days_from_monday()) % 7;
    let start = first.checked_sub_days(Days::new(back.into()))?;
    let index = (day - start).num_days();
    (0..42)
        .contains(&index)
        .then(|| ((index % 7) as f32, (index / 7) as f32))
}

impl View {
    pub fn today() -> NaiveDate {
        Local::now().date_naive()
    }

    pub fn day(&self) -> NaiveDate {
        self.picked.unwrap_or_else(Self::today)
    }

    /// The day picked: the month slides to show it when it is in another, the square glides to
    /// it within the same, and the day's events cross over.
    pub fn pick(&mut self, day: NaiveDate) {
        let today = Self::today();
        let before = self.day();
        let offset = months_between(today, day);
        let moved = offset != self.offset;
        self.picked = (day != today).then_some(day);
        self.offset = offset;
        self.motion.to_month(offset);
        if let Some(at) = cell(day, offset, self.week_start) {
            self.motion.select(at, day != today, moved);
        }
        self.close();
        self.motion.cross(before, day);
    }

    pub fn back_to_today(&mut self) {
        self.pick(Self::today());
    }

    /// Steps months, the day picked staying as it is.
    pub fn step(&mut self, months: i32) {
        self.offset += months;
        self.motion.to_month(self.offset);
        if let Some(at) = cell(self.day(), self.offset, self.week_start) {
            self.motion.select(at, self.picked.is_some(), true);
        } else {
            self.motion
                .picked
                .retarget(0.0, crate::components::button::FILL_SPRING);
        }
    }

    pub fn show_page(&mut self, page: Page) {
        self.page = page;
        self.open = None;
        self.motion.show_page(match page {
            Page::Events => 0.0,
            Page::Calendars => 1.0,
        });
    }

    /// Opens the event, or closes it when it is the one open. Keeps `details` ready for
    /// `measure()` right away, since `local_changed()` does not run `sync()`.
    pub fn toggle(&mut self, key: &str, description: Option<String>, buttons: bool) {
        let before = self.opened.take();
        let next = (before.as_deref() != Some(key)).then(|| key.to_owned());
        self.motion.open(before, next.as_deref());
        let mut details = Vec::new();
        if let Some(closing) = self.motion.closing.as_ref().map(|(key, _)| key.as_str())
            && let Some(entry) = self.details.iter().find(|(entry, _, _)| entry == closing)
        {
            details.push(entry.clone());
        }
        if let Some(opened) = &next {
            details.push((opened.clone(), description, buttons));
        }
        self.details = details;
        self.opened = next;
    }

    fn close(&mut self) {
        let before = self.opened.take();
        self.motion.open(before, None);
    }

    /// The opened event's details, `(how far open, full height)`, or the closing one's.
    pub fn unfolding(&self, key: &str) -> Option<(f32, f32)> {
        let height = self.motion.heights.get(key).copied()?;
        if self.opened.as_deref() == Some(key) {
            return Some((self.motion.open.value(), height));
        }
        match &self.motion.closing {
            Some((closing, fold)) if closing == key => Some((fold.value(), height)),
            _ => None,
        }
    }

    pub fn new_color(&self, count: usize) -> &'static str {
        self.color.unwrap_or_else(|| palette::nth(count))
    }

    pub fn sync(&mut self, state: &State, animate: bool) {
        let calendar = &state.calendar;
        self.week_start = calendar.week_start;
        let days: HashSet<NaiveDate> = calendar
            .events
            .iter()
            .flat_map(|event| {
                let (first, last) = event.days();
                first
                    .iter_days()
                    .take_while(move |day| *day <= last)
                    .take(62)
            })
            .collect();
        self.motion.marks(days, animate);
        self.motion.sources(
            calendar
                .calendars
                .iter()
                .map(|source| source.key.clone())
                .collect(),
            animate,
        );
        let closing = self.motion.closing.as_ref().map(|(key, _)| key.clone());
        self.details = [self.opened.clone(), closing]
            .into_iter()
            .flatten()
            .filter_map(|key| {
                let event = calendar.events.iter().find(|event| event.key == key)?;
                let buttons = event.link.is_some() || event.location.is_some();
                Some((key, event.description.clone(), buttons))
            })
            .collect();
        if let Some((number, text)) = &calendar.pasted
            && *number != self.pasted
        {
            self.pasted = *number;
            let text = text.trim();
            match self.field {
                Field::Link => self.link.push_str(text),
                Field::Name => self.name.push_str(&text.replace('\n', " ")),
                Field::None => {}
            }
        }
        if calendar.adding.added != self.added {
            self.link.clear();
            self.name.clear();
            self.color = None;
            self.field = Field::None;
            self.added = calendar.adding.added;
        }
        if !calendar.enabled {
            self.page = Page::Events;
        }
    }
}

fn months_between(from: NaiveDate, to: NaiveDate) -> i32 {
    (to.year() - from.year()) * 12 + i32::try_from(to.month()).unwrap_or(0)
        - i32::try_from(from.month()).unwrap_or(0)
}

impl features::Local for View {
    fn advance(&mut self, dt: f32, now: Instant) {
        self.motion.advance(dt, now);
    }

    fn is_settled(&self) -> bool {
        self.motion.is_settled()
    }

    fn measure(&mut self, measure: &Measure<'_>) -> bool {
        let mut changed = false;
        for (key, description, buttons) in &self.details {
            let lines = description.as_deref().map_or(0, |text| {
                measure
                    .wrapped_lines(text, agenda::DETAILS_SIZE, agenda::DETAILS_W)
                    .min(agenda::DETAILS_LINES)
            });
            let height = agenda::details_height(lines, *buttons);
            if self.motion.heights.insert(key.clone(), height) != Some(height) {
                changed = true;
            }
        }
        changed
    }

    fn panel_closed(&mut self) {
        self.offset = 0;
        self.picked = None;
        self.opened = None;
        self.open = None;
        self.field = Field::None;
        self.details.clear();
        let page = match self.page {
            Page::Events => 0.0,
            Page::Calendars => 1.0,
        };
        self.motion.settle(0, page);
    }

    fn panel_size(&self) -> Option<(f32, f32)> {
        Some((WIDTH, HEIGHT))
    }

    fn keyboard(&self) -> bool {
        self.page == Page::Calendars && self.field != Field::None
    }

    fn let_go(&mut self) {
        self.field = Field::None;
    }

    fn show(&mut self, view: &str) {
        self.page = match view {
            "calendars" => Page::Calendars,
            _ => Page::Events,
        };
        self.motion.page.reset(match self.page {
            Page::Events => 0.0,
            Page::Calendars => 1.0,
        });
    }
}

#[cfg(test)]
#[path = "view_test.rs"]
mod tests;
