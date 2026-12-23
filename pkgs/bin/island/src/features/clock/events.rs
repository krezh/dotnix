//! The events of one feed as island shows them, read with the `icalendar` crate: each repeating
//! one laid out over a stretch of time, moved and cancelled times taken into account, and what an
//! event links to found.

use std::{collections::HashMap, sync::Arc};

use chrono::{DateTime, Days, Local, NaiveDate, Utc};
use icalendar::{
    Calendar as Feed, CalendarDateTime, Component, DatePerhapsTime, Event as Raw, EventLike,
    EventStatus, parser,
};

use super::{
    about::About,
    abroad::Abroad,
    alarms::{self, Alarm},
    links::{self, Links},
    meta::Meta,
    repeats::Repeats,
    values::one_line,
    zones::Zones,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum When {
    /// Whole days, the last one included.
    Days(NaiveDate, NaiveDate),
    /// From one instant to another, in seconds.
    Span(i64, i64),
}

impl When {
    /// When it starts, as an instant; whole days start at this machine's midnight.
    pub fn starts(&self) -> i64 {
        match self {
            When::Span(from, _) => *from,
            When::Days(first, _) => first
                .and_hms_opt(0, 0, 0)
                .and_then(|at| at.and_local_timezone(Local).earliest())
                .map_or(0, |at| at.timestamp()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    pub uid: String,
    pub title: String,
    pub location: Option<String>,
    pub description: Option<String>,
    pub when: When,
    /// When it is where it was set, if clocks there differ from this machine's.
    pub zone: Option<Abroad>,
    /// One time of a repeating event, changed on its own.
    pub changed: bool,
    pub about: Arc<About>,
    pub alarms: Arc<[Alarm]>,
    pub tentative: bool,
    pub free: bool,
}

/// The stretch of time laid out, as instants.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub from: i64,
    pub to: i64,
}

/// Starts the name of an event without its own, which only its feed tells from others.
pub const NO_UID: &str = "island-no-uid-";

/// More are not laid out for one event.
const MOST_PER_EVENT: u16 = 4_000;

/// Where a moment falls: its day, for a whole day, or its instant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Moment {
    Day(NaiveDate),
    Instant(i64),
}

fn moment(value: &DatePerhapsTime, zones: &Zones) -> Moment {
    match value {
        DatePerhapsTime::Date(day) => Moment::Day(*day),
        DatePerhapsTime::DateTime(CalendarDateTime::Utc(at)) => Moment::Instant(at.timestamp()),
        DatePerhapsTime::DateTime(CalendarDateTime::Floating(wall)) => {
            Moment::Instant(zones.floating().instant(*wall))
        }
        DatePerhapsTime::DateTime(CalendarDateTime::WithTimezone { date_time, tzid }) => {
            Moment::Instant(zones.get(tzid).instant(*date_time))
        }
    }
}

/// Such as `-PT15M` or `P1DT2H`; weeks too.
pub fn duration(value: &str) -> Option<i64> {
    let value = value.trim();
    let (negative, value) = match value.as_bytes().first()? {
        b'-' => (true, &value[1..]),
        b'+' => (false, &value[1..]),
        _ => (false, value),
    };
    let value = value.strip_prefix(['P', 'p'])?;
    let mut seconds: i64 = 0;
    let mut number = String::new();
    let mut in_time = false;
    let mut any = false;
    for char in value.chars() {
        match char.to_ascii_uppercase() {
            'T' => in_time = true,
            digit if digit.is_ascii_digit() => number.push(digit),
            unit => {
                let count: i64 = number.parse().ok()?;
                number.clear();
                any = true;
                seconds += count
                    * match (unit, in_time) {
                        ('W', false) => 7 * 86_400,
                        ('D', false) => 86_400,
                        ('H', true) => 3_600,
                        ('M', true) => 60,
                        ('S', true) => 1,
                        _ => return None,
                    };
            }
        }
    }
    (any && number.is_empty()).then_some(if negative { -seconds } else { seconds })
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';') else {
            out.push_str(&rest[amp..]);
            rest = "";
            break;
        };
        let entity = &after[..semi];
        let decoded = match entity {
            "nbsp" => Some(' '),
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = &after[semi + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The address in a tag such as `<a href="https://example.com">`.
fn address(tag: &str) -> Option<String> {
    let at = tag.to_ascii_lowercase().find("href=")? + "href=".len();
    let rest = tag.get(at..)?;
    let address = match rest.chars().next()? {
        quote @ ('"' | '\'') => rest[1..].split(quote).next()?,
        _ => rest.split_whitespace().next()?,
    };
    let address = decode_entities(address);
    links::whole(&address).then_some(address)
}

fn is_tag(inside: &str) -> bool {
    let named =
        inside.starts_with(|first: char| first.is_ascii_alphabetic() || "/!".contains(first));
    let address = links::whole(inside.trim())
        || (inside.contains('@') && !inside.contains(char::is_whitespace));
    named && !address
}

/// Tags some calendars put in descriptions, taken out, with breaks kept as lines and the address
/// of a link kept after its words, unless those already say it.
pub fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut linked: Option<(usize, String)> = None;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            out.push_str(&rest[open..]);
            rest = "";
            break;
        };
        let inside = &rest[open + 1..open + close];
        if !is_tag(inside) {
            out.push('<');
            rest = &rest[open + 1..];
            continue;
        }
        let raw = inside.trim();
        let tag = raw.to_ascii_lowercase();
        if tag.starts_with("a ") {
            linked = address(raw).map(|address| (out.len(), address));
        } else if tag == "/a"
            && let Some((from, address)) = linked.take()
            && !decode_entities(&out[from..]).contains(&address)
        {
            out.push_str(&format!(" ({})", address.replace('&', "&amp;")));
        }
        if tag.starts_with("br") || tag == "/p" || tag == "/div" || tag == "/li" {
            out.push('\n');
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    let out = decode_entities(&out);
    let lines: Vec<&str> = out.lines().map(str::trim_end).collect();
    lines.join("\n").trim().to_owned()
}

fn text(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// What an event says of itself, apart from when.
struct Details {
    about: Arc<About>,
    title: String,
    location: Option<String>,
    description: Option<String>,
    alarms: Arc<[Alarm]>,
    tentative: bool,
    free: bool,
}

fn details(event: &Raw, mut about: About, zones: &Zones) -> Details {
    let location = event.get_location().and_then(one_line);
    let description = text(event.get_description()).map(|text| plain(&text));
    about.links = Links::of(event, location.as_deref(), description.as_deref());
    let tentative = event.get_status() == Some(EventStatus::Tentative);
    let free = event
        .property_value("TRANSP")
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("TRANSPARENT"));
    Details {
        title: event
            .get_summary()
            .map(|title| title.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| "Untitled event".to_owned()),
        location: location
            .filter(|location| !links::whole(location))
            .or_else(|| about.place.as_ref()?.words()),
        description: description.filter(|text| !text.is_empty()),
        alarms: alarms::of(event, zones),
        tentative,
        free,
        about: Arc::new(about),
    }
}

fn cancelled(event: &Raw) -> bool {
    event.get_status() == Some(EventStatus::Cancelled)
}

/// How long it lasts: days for a whole-day event, seconds otherwise.
#[derive(Clone, Copy)]
enum Length {
    Days(u64),
    Seconds(i64),
}

fn length(event: &Raw, start: Moment, zones: &Zones) -> Length {
    let end = event.get_end().map(|end| moment(&end, zones));
    let duration = event.property_value("DURATION").and_then(duration);
    match start {
        Moment::Day(first) => {
            let days = match (end, duration) {
                (Some(Moment::Day(last)), _) => (last - first).num_days(),
                (_, Some(seconds)) => seconds / 86_400,
                _ => 1,
            };
            Length::Days(u64::try_from(days.max(1)).unwrap_or(1))
        }
        Moment::Instant(from) => {
            let seconds = match (end, duration) {
                (Some(Moment::Instant(to)), _) => to - from,
                (_, Some(seconds)) => seconds,
                _ => 0,
            };
            Length::Seconds(seconds.max(0))
        }
    }
}

fn when(start: Moment, length: Length) -> Option<When> {
    match (start, length) {
        (Moment::Day(first), Length::Days(days)) => {
            let last = first.checked_add_days(Days::new(days.saturating_sub(1)))?;
            Some(When::Days(first, last))
        }
        (Moment::Instant(from), Length::Seconds(seconds)) => Some(When::Span(from, from + seconds)),
        (Moment::Instant(from), Length::Days(days)) => Some(When::Span(
            from,
            from + i64::try_from(days).unwrap_or(1) * 86_400,
        )),
        (Moment::Day(first), Length::Seconds(_)) => Some(When::Days(first, first)),
    }
}

fn overlaps(when: &When, window: Window) -> bool {
    match when {
        When::Span(from, to) => *to.max(from) >= window.from && *from <= window.to,
        When::Days(first, last) => {
            let start = first
                .and_hms_opt(0, 0, 0)
                .map_or(i64::MIN, |at| at.and_utc().timestamp() - 86_400);
            let end = last
                .and_hms_opt(23, 59, 59)
                .map_or(i64::MAX, |at| at.and_utc().timestamp() + 86_400);
            end >= window.from && start <= window.to
        }
    }
}

/// How far before the window one that started still reaches into it, in seconds.
fn reach(length: Length) -> i64 {
    match length {
        Length::Days(days) => (i64::try_from(days).unwrap_or(1) + 1) * 86_400,
        Length::Seconds(seconds) => seconds,
    }
}

/// Every time the event happens in the window, as moments like its start. One too frequent to lay
/// out over the whole window is laid out around `now`. A repeat the crate cannot lay out shows only
/// its first time.
fn times(
    repeats: Option<&Repeats>,
    start: Moment,
    length: Length,
    window: Window,
    now: i64,
) -> Vec<Moment> {
    let Some(repeats) = repeats else {
        return vec![start];
    };
    let reach = reach(length);
    let lay_out = |from: i64| {
        repeats
            .set
            .clone()
            .after(repeats.bound(from))
            .before(repeats.bound(window.to))
            .all(MOST_PER_EVENT)
    };
    let mut laid = lay_out(window.from - reach);
    if laid.limited
        && let (Some(first), Some(last)) = (laid.dates.first(), laid.dates.last())
    {
        let every = (last.timestamp() - first.timestamp()) / i64::from(MOST_PER_EVENT - 1);
        let from = now - reach - every * i64::from(MOST_PER_EVENT / 4);
        laid = lay_out(from.max(window.from - reach));
    }
    let mut times: Vec<Moment> = laid
        .dates
        .into_iter()
        .map(|at| match start {
            Moment::Day(_) => Moment::Day(at.naive_local().date()),
            Moment::Instant(_) => Moment::Instant(repeats.instant(at)),
        })
        .collect();
    times.dedup();
    times
}

fn occurrence(uid: &str, details: &Details, when: When, zone: Option<Abroad>) -> Occurrence {
    Occurrence {
        uid: uid.to_owned(),
        title: details.title.clone(),
        location: details.location.clone(),
        description: details.description.clone(),
        when,
        zone,
        changed: false,
        about: details.about.clone(),
        alarms: details.alarms.clone(),
        tentative: details.tentative,
        free: details.free,
    }
}

/// One time of a repeating event changed on its own.
fn moved(
    uid: &str,
    event: &Raw,
    window: Window,
    zones: &Zones,
    repeats: Option<&Repeats>,
) -> Option<Occurrence> {
    if cancelled(event) {
        return None;
    }
    let start = moment(&event.get_start()?, zones);
    let when = when(start, length(event, start, zones))?;
    if !overlaps(&when, window) {
        return None;
    }
    let zone = Abroad::of(event, &when, zones);
    let about = About::of(event, repeats.map(|repeats| repeats.cadence.clone()));
    Some(Occurrence {
        changed: true,
        ..occurrence(uid, &details(event, about, zones), when, zone)
    })
}

fn unreadable(text: &str, error: &str) -> String {
    let line: String = error
        .split_once("at line ")
        .map(|(_, rest)| rest.chars().take_while(char::is_ascii_digit).collect())
        .unwrap_or_default();
    if line.is_empty() || !text.contains("BEGIN:VCALENDAR") {
        "it is not a calendar".to_owned()
    } else {
        format!("line {line} of the calendar cannot be read")
    }
}

pub(super) fn parse(text: &str) -> Result<Feed, String> {
    let text = parser::unfold(text);
    let mut feed =
        parser::read_calendar(&text).map_err(|error| unreadable(&text, &error.to_string()))?;
    for component in &mut feed.components {
        links::number_meetings(component);
    }
    Ok(feed.into())
}

/// What the feed says of itself, and every occurrence in the window, in no particular order.
pub fn read(
    text: &str,
    window: Window,
    now: DateTime<Utc>,
) -> Result<(Meta, Vec<Occurrence>), String> {
    let feed = parse(text)?;
    Ok((Meta::of(&feed), occurrences(&feed, window, now)))
}

fn occurrences(feed: &Feed, window: Window, now: DateTime<Utc>) -> Vec<Occurrence> {
    let zones = Zones::read(feed, window.to);
    let mut series: HashMap<String, (Option<icalendar::CalendarEvent<'_>>, Vec<&Raw>)> =
        HashMap::new();
    for (index, event) in feed.calendar_events().enumerate() {
        let uid = text_of_uid(event.event(), index);
        let entry = series.entry(uid).or_default();
        if event.get_recurrence_id().is_some() {
            entry.1.push(event.event());
        } else {
            entry.0 = Some(event);
        }
    }
    let mut out = Vec::new();
    for (uid, (master, overrides)) in series {
        let first = out.len();
        let mut replaced: HashMap<Moment, &Raw> = HashMap::new();
        for each in overrides {
            if let Some(id) = each.get_recurrence_id() {
                replaced.insert(moment(&id, &zones), each);
            }
        }
        let repeats = master
            .as_ref()
            .and_then(|master| Repeats::of(master, &zones));
        let repeats = repeats.as_ref();
        if let Some(master) = master.filter(|master| !cancelled(master.event()))
            && let Some(start) = master.get_start().map(|start| moment(&start, &zones))
        {
            let about = About::of(
                master.event(),
                repeats.map(|repeats| repeats.cadence.clone()),
            );
            let details = details(master.event(), about, &zones);
            let length = length(master.event(), start, &zones);
            for time in times(repeats, start, length, window, now.timestamp()) {
                if let Some(other) = replaced.remove(&time) {
                    if let Some(found) = moved(&uid, other, window, &zones, repeats) {
                        out.push(found);
                    }
                    continue;
                }
                if let Some(when) = when(time, length)
                    && overlaps(&when, window)
                {
                    let zone = Abroad::of(master.event(), &when, &zones);
                    out.push(occurrence(&uid, &details, when, zone));
                }
            }
        }
        for other in replaced.into_values() {
            if let Some(found) = moved(&uid, other, window, &zones, repeats) {
                out.push(found);
            }
        }
        alarms::once(&mut out[first..]);
    }
    out
}

fn text_of_uid(event: &Raw, index: usize) -> String {
    text(event.get_uid()).unwrap_or_else(|| format!("{NO_UID}{index}"))
}

#[cfg(test)]
#[path = "events_test.rs"]
mod tests;
