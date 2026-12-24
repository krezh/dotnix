//! An event as a row: its hours and calendar over its title and place, led by its calendar's
//! color, saying when it is under way or how soon it starts.

use chrono::NaiveDate;

use super::{
    facts,
    state::{Calendar, Event},
    view::View,
    words,
};
use crate::{
    components::card::Look,
    features::PanelCx,
    panel::{Block, FrameView, Handler, Item, Lead, Mark, Tint, Trail},
    theme::{ACCENT, OVERLAY1, SUBTEXT1, YELLOW},
    units,
};

/// Stands over the title of an invitation still unanswered.
pub const NO_REPLY: &str = "No reply";

/// How much of its lead's side the mark of a repeating event takes.
const MARK: f32 = 0.4;

/// What an event's row is named, which its view grows out of.
pub fn row_id(key: &str) -> String {
    format!("calendar-frame-{key}")
}

/// Its glyph in its color, marked when it repeats.
pub fn mark(event: &Event, tint: u32, p: &PanelCx<'_>) -> Option<Mark> {
    let glyph = if event.declined() {
        "calendar-declined"
    } else if event.all_day() {
        "calendar-day"
    } else {
        "calendar-event"
    };
    let mark = Mark::Glyph(p.glyph(glyph)?, tint);
    Some(match p.glyph("calendar-repeats") {
        Some(repeats) if event.repeats() => Mark::Marked(Box::new(mark), repeats, tint, MARK),
        _ => mark,
    })
}

/// How it stands, in a word each.
pub fn standing(event: &Event) -> impl Iterator<Item = &'static str> {
    [
        (event.maybe(), "Tentative"),
        (event.free, "Free"),
        (event.declined(), "Declined"),
    ]
    .into_iter()
    .filter_map(|(so, word)| so.then_some(word))
}

/// Where a row is listed.
pub struct Listing {
    /// Under this day; `None` among days, so the row names its own.
    day: Option<NaiveDate>,
    today: NaiveDate,
    now: i64,
}

impl Listing {
    pub fn new(day: Option<NaiveDate>, now: i64) -> Self {
        Self {
            day,
            today: View::today(),
            now,
        }
    }
}

fn overline(event: &Event, calendar: &Calendar, listing: &Listing) -> String {
    let name = calendar.name(event);
    let when = match listing.day {
        Some(day) => words::day_progress(event, day)
            .into_iter()
            .chain([if event.all_day() {
                "All day".to_owned()
            } else {
                words::hours(event)
            }])
            .collect(),
        None => vec![words::dated(event, listing.today)],
    };
    when.into_iter()
        .chain((!name.is_empty()).then(|| name.to_owned()))
        .chain(standing(event).map(str::to_owned))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// How long is left of it, while it is under way.
pub fn left(event: &Event, now: i64) -> Option<String> {
    (!event.all_day() && event.starts() <= now && now < event.ends()).then(|| {
        let left = units::span(u64::try_from(event.ends() - now).unwrap_or(0));
        format!("Now · {left} left")
    })
}

/// How it stands at `now`: under way, later today, or neither.
fn trail(event: &Event, now: i64, today: bool) -> Option<Trail> {
    if event.all_day() || !today {
        return None;
    }
    if let Some(left) = left(event, now) {
        return Some(Trail::Status(left.into(), ACCENT));
    }
    (event.starts() > now).then(|| Trail::Faint(words::until(event.starts(), now).into()))
}

pub fn row(
    event: &Event,
    calendar: &Calendar,
    listing: &Listing,
    click: Handler,
    hover: Option<Handler>,
    p: &PanelCx<'_>,
) -> Block {
    let now = listing.now;
    let today = match listing.day {
        Some(day) => day == listing.today,
        None => event.on(listing.today),
    };
    let tint = calendar.color(event);
    let muted = event.muted(now);
    let item = Item {
        id: format!("calendar-event-{}", event.key).into(),
        lead: Some(Lead {
            mark: mark(event, tint, p),
            tint: Some(tint),
            faded: muted,
            ..Default::default()
        }),
        overline: Some(overline(event, calendar, listing).into()),
        title: event.title.clone().into(),
        title_color: muted.then_some(OVERLAY1),
        detail: facts::place(event)
            .map(|(name, _)| name)
            .unwrap_or_default()
            .into(),
        tinted: if event.unanswered(now) {
            vec![
                Tint::Overline(" ·".into(), SUBTEXT1),
                Tint::Overline(format!(" {NO_REPLY}").into(), YELLOW),
            ]
        } else {
            Vec::new()
        },
        trail: trail(event, now, today).into_iter().collect(),
        ..Default::default()
    };
    Block::Frame(
        FrameView {
            on_click: Some(click),
            on_hover: hover,
            ..FrameView::new(row_id(&event.key), Look::Inset)
        },
        vec![Block::Item(item, Vec::new())],
    )
}

#[cfg(test)]
#[path = "agenda_test.rs"]
mod tests;
