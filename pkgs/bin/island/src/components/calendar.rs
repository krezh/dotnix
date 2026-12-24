//! A month of days, with today marked, buttons to step between months, and optionally a day
//! picked and small dots under days in the colors of what falls on them. Stepping slides one
//! month out as the next comes in, its title rolling over, and the picked day's square glides
//! from day to day.

use std::rc::Rc;

use chrono::{NaiveDate, Weekday};

use crate::panel::{Handler, Ui};

pub type Pick = Rc<dyn Fn(NaiveDate, &mut dyn Ui)>;

/// Dots drawn under a day: at most this many, then a plus.
pub const MOST_DOTS: usize = 3;

pub struct DayMarks {
    pub day: NaiveDate,
    /// One color for each thing on the day, in order.
    pub colors: Vec<u32>,
    /// How far its dots have grown in, 0 to 1, such as ones just arrived.
    pub grow: f32,
}

/// The square behind the picked day, in the cells of the month at `offset`: a column from the
/// week's first day and a row from the top, each fractional while it glides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selection {
    pub column: f32,
    pub row: f32,
    pub opacity: f32,
}

pub struct CalendarView {
    /// Months away from the current one.
    pub offset: i32,
    /// Where the months stand while they slide, in months away from the current one; `offset`
    /// once settled.
    pub position: f32,
    pub week_start: Weekday,
    /// Shown as chosen, unless it is today, which is marked anyway.
    pub picked: Option<NaiveDate>,
    /// Drawn in place of the picked day's own fill, so it can glide.
    pub selection: Option<Selection>,
    pub marks: Vec<DayMarks>,
    /// Days whose number takes a color, such as holidays; today keeps its own.
    pub tints: Vec<(NaiveDate, u32)>,
    /// Days can be clicked to pick them.
    pub on_pick: Option<Pick>,
    pub on_previous: Handler,
    pub on_next: Handler,
    /// Back to this month and today, shown while another month or day is.
    pub on_today: Handler,
}

impl CalendarView {
    pub fn new(offset: i32, on_previous: Handler, on_next: Handler, on_today: Handler) -> Self {
        Self {
            offset,
            position: offset as f32,
            week_start: Weekday::Mon,
            picked: None,
            selection: None,
            marks: Vec::new(),
            tints: Vec::new(),
            on_pick: None,
            on_previous,
            on_next,
            on_today,
        }
    }
}
