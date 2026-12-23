//! Each island's own part of the calendar panel: the month shown, the day picked, what is searched
//! for, the event opened, which view shows, and the calendar being added or changed.

use std::{collections::HashSet, time::Instant};

use chrono::{Datelike, Days, Local, Months, NaiveDate, Weekday};

use super::{
    editor::{EDIT, SIGN_IN, USERNAME},
    form::{Form, How},
    holidays::{self, Country, Holidays, country_key},
    list::{self, List},
    motion::Motion,
    search::{self, Found},
    soon,
    state::{Calendar, Check, Fault, Own, Source, State},
};
use crate::{
    features, palette, time,
    ui::{BLOCK_GAP, HEADER_GAP, HEADER_H, INSET},
};

/// What `island ctl open` calls the panel.
pub const PANEL: &str = "calendar";
/// Starts the name of the view that is one event.
const EVENT: &str = "event:";

pub const WIDTH: f32 = 760.0;
/// What the month and the day's events stand in.
pub const BODY_H: f32 = 340.0;
/// How much of what is over the event the keys are on shows.
const OVER_CHOSEN: f32 = 120.0;
pub const STRIP_H: f32 = crate::components::tabs::STRIP_H;
pub const HEIGHT: f32 = 2.0 * INSET + HEADER_H + HEADER_GAP + STRIP_H + BLOCK_GAP + BODY_H;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Events,
    Calendars,
}

impl Page {
    /// Where it is among the pages.
    fn at(self) -> f32 {
        match self {
            Self::Events => 0.0,
            Self::Calendars => 1.0,
        }
    }
}

/// What a card opened by a heading's + adds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Add {
    Calendar,
    Country,
}

impl Add {
    /// Tells its card from the rows that open.
    pub fn key(self) -> &'static str {
        match self {
            Self::Calendar => "add-calendar",
            Self::Country => "add-country",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Field {
    #[default]
    None,
    Link,
    Name,
    /// The search for a country whose holidays to add.
    Country,
    /// The search for events.
    Search,
    /// Those of the form that changes a calendar.
    EditName,
    EditLink,
    Username,
    /// A password or a token.
    Secret,
}

pub struct View {
    pub page: Page,
    /// Months away from the current one.
    pub offset: i32,
    /// `None` for today.
    pub picked: Option<NaiveDate>,
    /// An event's key.
    pub opened: Option<String>,
    /// What events are searched for.
    pub query: String,
    /// What it finds, while it says anything.
    pub found: Option<Found>,
    /// The event found that the keys or the pointer came to last, by its key.
    pub chosen: Option<String>,
    /// The calendar or country opened in place, by its key.
    pub expanded: Option<String>,
    pub adding: Option<Add>,
    /// The country whose regions are listed, by its code.
    pub region: Option<String>,
    pub link: String,
    pub name: String,
    pub country: String,
    pub color: Option<&'static str>,
    pub field: Field,
    /// Typed in since they were last sent.
    pub retyped: Vec<Field>,
    /// What is typed to change a calendar, kept until its form has folded away.
    pub form: Option<Form>,
    pub editing: bool,
    /// The last pasted text taken, by its number.
    pub pasted: u64,
    /// Calendars added, as the state last said, so the fields clear once one more is.
    pub added: u64,
    /// Calendars changed, likewise.
    pub edited: u64,
    pub week_start: Weekday,
    pub motion: Motion,
}

impl Default for View {
    fn default() -> Self {
        Self {
            page: Page::Events,
            offset: 0,
            picked: None,
            opened: None,
            query: String::new(),
            found: None,
            chosen: None,
            expanded: None,
            adding: None,
            region: None,
            link: String::new(),
            name: String::new(),
            country: String::new(),
            color: None,
            field: Field::None,
            retyped: Vec::new(),
            form: None,
            editing: false,
            pasted: 0,
            added: 0,
            edited: 0,
            week_start: Weekday::Mon,
            motion: Motion::default(),
        }
    }
}

/// The view of the event `key` opened on `day`, for opening the panel on it.
pub fn event_view(day: NaiveDate, key: &str) -> String {
    format!("{EVENT}{day}:{key}")
}

fn event_in(view: &str) -> Option<(NaiveDate, &str)> {
    let (day, key) = view.strip_prefix(EVENT)?.split_once(':')?;
    Some((day.parse().ok()?, key))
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
        .then_some(((index % 7) as f32, (index / 7) as f32))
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
        let before = self.day();
        self.turn_to(day);
        self.drop_event();
        // What was found has the day's events glide into place instead.
        if self.found.is_none() {
            self.motion.cross(before, day);
        }
    }

    /// The day picked by a click, which ends a search.
    pub fn choose(&mut self, day: NaiveDate, calendar: &Calendar) {
        self.pick(day);
        if self.found.is_some() {
            self.clear_search(calendar);
        }
    }

    /// The month and the square to `day`, what is listed beside them staying.
    fn turn_to(&mut self, day: NaiveDate) {
        let today = Self::today();
        let offset = months_between(today, day);
        let moved = offset != self.offset;
        self.picked = (day != today).then_some(day);
        self.offset = offset;
        self.motion.to_month(offset);
        if let Some(at) = cell(day, offset, self.week_start) {
            self.motion.select(at, day != today, moved);
        }
    }

    pub fn back_to_today(&mut self, calendar: &Calendar) {
        self.choose(Self::today(), calendar);
    }

    /// Whether the keys go into a field on show.
    pub fn typing(&self) -> bool {
        match self.page {
            Page::Events => self.field == Field::Search && self.opened.is_none(),
            Page::Calendars => !matches!(self.field, Field::None | Field::Search),
        }
    }

    /// The search changed: what it now finds comes in from its top.
    pub fn typed(&mut self, calendar: &Calendar) {
        self.chosen = None;
        self.motion.glass.out();
        self.motion.seek(0.0);
        self.find(calendar, true);
    }

    pub fn clear_search(&mut self, calendar: &Calendar) {
        self.query.clear();
        self.typed(calendar);
    }

    /// Lists what the search finds, or the day's events without one, and marks its days.
    fn find(&mut self, calendar: &Calendar, animate: bool) {
        self.found = search::find(calendar, &self.query, time::now());
        if self.found.is_some() && self.motion.list.is_none() {
            let day = self.day();
            self.motion.list = Some(List::resting(list::day(calendar, day), list::scroll(day)));
        }
        let day = self.day();
        if let Some(list) = &mut self.motion.list {
            let spots = match &self.found {
                Some(found) => list::found(found),
                None => list::day(calendar, day),
            };
            if animate {
                list.aim(spots);
            } else {
                *list = List::resting(spots, std::mem::take(&mut list.scroll));
            }
        }
        self.chosen.take_if(|key| {
            !self
                .found
                .as_ref()
                .is_some_and(|found| found.events.contains(key))
        });
        if self.motion.glass.shown.target() > 0.0 {
            let place = self
                .chosen
                .as_ref()
                .and_then(|key| self.motion.list.as_ref()?.place(key));
            match place {
                Some(y) => self.motion.glass.aim(y),
                None => self.motion.glass.out(),
            }
        }
        let days: HashSet<NaiveDate> = calendar
            .events
            .iter()
            .filter(|event| {
                self.found
                    .as_ref()
                    .is_none_or(|found| found.events.contains(&event.key))
            })
            .flat_map(|event| {
                let (first, last) = event.days();
                first
                    .iter_days()
                    .take_while(move |day| *day <= last)
                    .take(62)
            })
            .collect();
        self.motion.marks(days, animate);
    }

    /// Moves along what is found, from the event come to last.
    pub fn step_chosen(&mut self, by: isize) {
        let Some(found) = &self.found else {
            return;
        };
        let at = found
            .listed()
            .position(|key| Some(key) == self.chosen.as_ref());
        let last = found.count().saturating_sub(1);
        let to = at.map_or(0, |at| at.saturating_add_signed(by).min(last));
        let Some(key) = found.listed().nth(to).cloned() else {
            return;
        };
        if let Some(y) = self.motion.list.as_ref().and_then(|list| list.place(&key)) {
            self.motion.glass.aim(y);
            self.motion.seek(if to == 0 {
                0.0
            } else {
                (y - OVER_CHOSEN).max(0.0)
            });
        }
        self.chosen = Some(key);
    }

    /// The pointer came to the event, so the keys go on from there.
    pub fn point(&mut self, key: &str) {
        self.chosen = Some(key.to_owned());
        self.motion.glass.out();
    }

    /// Opens the event come to last, or the first found.
    pub fn open_chosen(&mut self, calendar: &Calendar) {
        let Some(found) = &self.found else {
            return;
        };
        let key = self.chosen.as_ref().or_else(|| found.listed().next());
        if let Some(event) = calendar.events.iter().find(|event| Some(&event.key) == key) {
            self.open_event_on(event.days().0, &event.key);
        }
    }

    /// Whether the event has a row in what is listed, for its view to grow out of.
    pub fn lists(&self, key: &str, calendar: &Calendar) -> bool {
        match &self.found {
            Some(found) => found.listed().any(|each| each == key),
            None => calendar.on(self.day()).any(|event| event.key == key),
        }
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
        self.region = None;
        self.motion.show_page(page.at());
    }

    /// Opens the event in place of the day, growing out of its row.
    pub fn open_event(&mut self, key: &str) {
        if self.opened.as_deref() == Some(key) {
            return;
        }
        self.chosen = None;
        self.motion.glass.out();
        self.motion.grow_event(key);
        self.opened = Some(key.to_owned());
    }

    /// As [`Self::open_event`], the month turning to its day under it.
    pub fn open_event_on(&mut self, day: NaiveDate, key: &str) {
        if day != self.day() {
            self.turn_to(day);
        }
        self.open_event(key);
    }

    /// Back to the day, the event shrinking into its row.
    pub fn back(&mut self) {
        if let Some(key) = self.opened.take() {
            self.motion.shrink_event(key);
        }
    }

    /// The key of the event opened, or on its way back into its row.
    pub fn event_shown(&self) -> Option<&String> {
        self.opened.as_ref().or(self.motion.closing.as_ref())
    }

    /// The event `key` open on `day`, at once.
    fn land(&mut self, day: NaiveDate, key: &str) {
        self.query.clear();
        self.found = None;
        self.chosen = None;
        self.pick(day);
        self.motion.land(self.offset);
        self.opened = Some(key.to_owned());
    }

    fn drop_event(&mut self) {
        self.opened = None;
        self.motion.drop_event();
    }

    /// Closes the row that is open, saying which.
    fn collapse(&mut self) -> Option<String> {
        self.stop_editing();
        let open = self.expanded.take();
        if let Some(open) = &open {
            self.motion.unfold(open, false);
        }
        open
    }

    /// Opens the row in place, closing the one open, or closes it if it was that one.
    pub fn toggle_row(&mut self, key: &str) {
        self.region = None;
        let before = self.collapse();
        if before.as_deref() != Some(key) {
            self.motion.unfold(key, true);
            self.expanded = Some(key.to_owned());
        }
    }

    /// The form for changing the calendar opens in place of what is set for it.
    pub fn edit(&mut self, source: &Source, own: &Own) {
        for fold in [SIGN_IN, USERNAME] {
            self.motion.unfolding.remove(fold);
        }
        self.form = Some(Form::of(source, own));
        self.editing = true;
        self.field = Field::EditName;
        self.motion.unfold(EDIT, true);
    }

    pub fn stop_editing(&mut self) {
        if !self.editing {
            return;
        }
        self.editing = false;
        self.field = Field::None;
        self.motion.unfold(EDIT, false);
    }

    /// Signs in as picked, the fields it needs opening under the choice.
    pub fn sign_in(&mut self, how: How) {
        let Some(form) = &mut self.form else {
            return;
        };
        let (before, asked) = (form.how, form.asks);
        form.sign_in(how);
        if before == how {
            return;
        }
        if before == How::None {
            self.motion.unfolding.remove(USERNAME);
        } else if form.asks != asked {
            self.motion.unfold(USERNAME, form.asks == How::Password);
        }
        if (before == How::None) != (how == How::None) {
            self.motion.unfold(SIGN_IN, how != How::None);
        }
        self.field = match how {
            How::None => Field::None,
            How::Password => Field::Username,
            How::Token => Field::Secret,
        };
    }

    /// The typing to the form's next field, or the one before.
    pub fn next_field(&mut self, back: bool) {
        let Some(form) = &self.form else {
            return;
        };
        let fields = form.fields();
        let at = fields
            .iter()
            .position(|field| *field == self.field)
            .unwrap_or(0);
        let step = if back { fields.len() - 1 } else { 1 };
        self.field = fields[(at + step) % fields.len()];
    }

    /// A row just added comes in open.
    fn expand_new(&mut self, key: String) {
        self.collapse();
        self.expanded = Some(key);
    }

    pub fn open_add(&mut self, add: Add) {
        if self.adding == Some(add) {
            return;
        }
        self.close_add();
        self.collapse();
        self.region = None;
        self.adding = Some(add);
        self.field = match add {
            Add::Calendar => Field::Link,
            Add::Country => Field::Country,
        };
        self.motion.unfold(add.key(), true);
    }

    pub fn close_add(&mut self) {
        self.field = Field::None;
        if let Some(add) = self.adding.take() {
            self.motion.unfold(add.key(), false);
        }
    }

    /// What is typed in changed, so what was wrong with it no longer is.
    pub fn retype(&mut self) {
        if !self.retyped.contains(&self.field) {
            self.retyped.push(self.field);
        }
    }

    /// Whether `field` still holds what `check` turned down for `fault`.
    pub fn wrong(&self, field: Field, fault: Fault, check: &Check) -> bool {
        check.fault == Some(fault) && !self.retyped.contains(&field)
    }

    pub fn country_added(&mut self, code: &str) {
        self.country.clear();
        self.close_add();
        self.expand_new(country_key(code));
    }

    /// The one picked, or the first no calendar has.
    pub fn new_color(&self, calendars: &[Source]) -> &'static str {
        let free = |name: &&str| !calendars.iter().any(|each| each.color.value == *name);
        self.color
            .or_else(|| palette::NAMES.into_iter().find(free))
            .unwrap_or_else(|| palette::nth(calendars.len()))
    }

    /// The countries the search finds that are not followed yet.
    pub fn countries_found(&self, holidays: &Holidays) -> Vec<&'static holidays::Known> {
        let taken: Vec<&str> = holidays
            .countries
            .iter()
            .map(|country| country.code.as_str())
            .collect();
        holidays::matches(&self.country, &taken)
    }

    /// Text just read from the clipboard goes into the field being typed in, once.
    fn paste(&mut self, calendar: &Calendar) {
        let Some((number, text)) = &calendar.pasted else {
            return;
        };
        if *number == self.pasted {
            return;
        }
        self.pasted = *number;
        self.retype();
        let text = text.trim();
        let line = text.replace('\n', " ");
        match self.field {
            Field::Link => self.link.push_str(text),
            Field::Name => self.name.push_str(&line),
            Field::Country => self.country.push_str(&line),
            Field::Search => {
                self.query.push_str(&line);
                self.typed(calendar);
            }
            Field::None => {}
            field => {
                if let Some(form) = &mut self.form {
                    form.paste(field, text);
                }
            }
        }
    }

    pub fn sync(&mut self, state: &State, animate: bool) {
        let calendar = &state.calendar;
        self.week_start = calendar.week_start;
        self.paste(calendar);
        self.find(calendar, animate);
        self.motion
            .soon(soon::at(calendar, state.minute * 60), animate);
        self.motion.sources(
            calendar
                .calendars
                .iter()
                .map(|source| source.key.clone())
                .chain(calendar.holidays.countries.iter().map(Country::key))
                .collect(),
            animate,
        );
        // Moved or gone, so there is nothing left to show or to go back into.
        let shown = self.event_shown();
        if shown.is_some_and(|key| !calendar.events.iter().any(|event| event.key == *key)) {
            self.drop_event();
        }
        if calendar.editing.done != self.edited {
            self.edited = calendar.editing.done;
            self.stop_editing();
        }
        if calendar.adding.done != self.added {
            self.link.clear();
            self.name.clear();
            self.color = None;
            if self.adding == Some(Add::Calendar) {
                self.close_add();
                if let Some(new) = calendar.calendars.last() {
                    self.expand_new(new.key.clone());
                }
            }
            self.added = calendar.adding.done;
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
        if !self.editing && !self.motion.unfolding.contains_key(EDIT) {
            self.form = None;
        }
    }

    fn is_settled(&self) -> bool {
        self.motion.is_settled()
    }

    fn panel_closed(&mut self) {
        self.offset = 0;
        self.picked = None;
        self.opened = None;
        self.query.clear();
        self.found = None;
        self.chosen = None;
        self.expanded = None;
        self.form = None;
        self.editing = false;
        self.adding = None;
        self.region = None;
        self.field = Field::None;
        self.country.clear();
        self.motion.settle(0, self.page.at());
    }

    fn panel_size(&self) -> Option<(f32, f32)> {
        match self.page {
            Page::Events => Some((WIDTH, HEIGHT)),
            // As tall as what it holds.
            Page::Calendars => None,
        }
    }

    fn keyboard(&self) -> bool {
        self.typing()
    }

    fn let_go(&mut self) {
        self.field = Field::None;
    }

    fn show(&mut self, view: &str) {
        self.drop_event();
        self.page = match view {
            "calendars" => Page::Calendars,
            _ => Page::Events,
        };
        self.motion.page.reset(self.page.at());
        if let Some((day, key)) = event_in(view) {
            self.land(day, key);
        }
    }
}

#[cfg(test)]
#[path = "view_test.rs"]
mod tests;
