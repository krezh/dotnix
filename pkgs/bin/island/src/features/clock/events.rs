//! The events of one feed as island shows them, read with the `icalendar` crate: each repeating
//! one laid out over a stretch of time, moved and cancelled times taken into account, and what an
//! event links to found.

use std::collections::HashMap;

use chrono::{DateTime, Days, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use icalendar::{
    Calendar as Feed, CalendarDateTime, Component, DatePerhapsTime, Event as Raw, EventLike,
    EventStatus,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum When {
    /// Whole days, the last one included.
    Days(NaiveDate, NaiveDate),
    /// From one instant to another, in seconds.
    Span(i64, i64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    pub uid: String,
    pub title: String,
    pub location: Option<String>,
    pub description: Option<String>,
    /// Where it is held online, or what it links to.
    pub link: Option<String>,
    pub when: When,
    /// How long before it starts its own alarm goes off, in seconds, if it has one.
    pub alarm: Option<i64>,
    pub tentative: bool,
    pub free: bool,
}

/// The stretch of time laid out, as instants.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub from: i64,
    pub to: i64,
}

/// More are not laid out for one event.
const MOST_PER_EVENT: u16 = 4_000;

/// Where a moment falls: its day, for a whole day, or its instant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Moment {
    Day(NaiveDate),
    Instant(i64),
}

fn local_instant(wall: NaiveDateTime) -> i64 {
    Local
        .from_local_datetime(&wall)
        .earliest()
        .or_else(|| {
            Local
                .from_local_datetime(&(wall + chrono::Duration::hours(1)))
                .earliest()
        })
        .map_or_else(|| wall.and_utc().timestamp(), |at| at.timestamp())
}

/// A zone the `TZID` does not name, such as Windows' own names, is taken as this machine's.
fn moment(value: DatePerhapsTime) -> Moment {
    match value {
        DatePerhapsTime::Date(day) => Moment::Day(day),
        DatePerhapsTime::DateTime(CalendarDateTime::Utc(at)) => Moment::Instant(at.timestamp()),
        DatePerhapsTime::DateTime(CalendarDateTime::Floating(wall)) => {
            Moment::Instant(local_instant(wall))
        }
        DatePerhapsTime::DateTime(CalendarDateTime::WithTimezone { date_time, tzid }) => {
            match tzid.trim().parse::<chrono_tz::Tz>() {
                Ok(zone) => Moment::Instant(
                    zone.from_local_datetime(&date_time)
                        .earliest()
                        .map_or_else(|| local_instant(date_time), |at| at.timestamp()),
                ),
                Err(_) => Moment::Instant(local_instant(date_time)),
            }
        }
    }
}

/// Such as `-PT15M` or `P1DT2H`; weeks too.
fn duration(value: &str) -> Option<i64> {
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

fn link_in(text: &str) -> Option<String> {
    let start = text.find("https://").or_else(|| text.find("http://"))?;
    let rest = &text[start..];
    let end = rest
        .find(|char: char| char.is_whitespace() || matches!(char, '<' | '>' | '"' | ')' | ']'))
        .unwrap_or(rest.len());
    Some(rest[..end].trim_end_matches(['.', ',', ';']).to_owned())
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

/// Tags some calendars put in descriptions, taken out, with breaks kept as lines.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            out.push_str(&rest[open..]);
            rest = "";
            break;
        };
        let tag = rest[open + 1..open + close].trim().to_ascii_lowercase();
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

fn alarm(event: &Raw) -> Option<i64> {
    event
        .components()
        .iter()
        .filter(|child| child.component_kind() == "VALARM")
        .filter_map(|alarm| {
            let trigger = alarm.properties().get("TRIGGER")?;
            let parameter = |name: &str| {
                trigger
                    .params()
                    .get(name)
                    .map(|parameter| parameter.value().to_ascii_uppercase())
            };
            if parameter("RELATED").as_deref() == Some("END")
                || parameter("VALUE").as_deref() == Some("DATE-TIME")
            {
                return None;
            }
            let before = -duration(trigger.value())?;
            (before >= 0).then_some(before)
        })
        .max()
}

fn text(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// What an event says of itself, apart from when.
struct Details {
    title: String,
    location: Option<String>,
    description: Option<String>,
    link: Option<String>,
    alarm: Option<i64>,
    tentative: bool,
    free: bool,
}

fn web_link(value: Option<&str>) -> Option<String> {
    let value = text(value)?;
    link_in(&value).filter(|found| found == &value)
}

fn details(event: &Raw) -> Details {
    let location = text(event.get_location());
    let description = text(event.get_description()).map(|text| plain(&text));
    let link = web_link(event.get_url())
        .or_else(|| web_link(event.property_value("CONFERENCE")))
        .or_else(|| web_link(event.property_value("X-GOOGLE-CONFERENCE")))
        .or_else(|| web_link(event.property_value("X-MICROSOFT-SKYPETEAMSMEETINGURL")))
        .or_else(|| location.as_deref().and_then(link_in))
        .or_else(|| description.as_deref().and_then(link_in));
    let tentative = event.get_status() == Some(EventStatus::Tentative);
    let free = event
        .property_value("TRANSP")
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("TRANSPARENT"));
    Details {
        title: text(event.get_summary()).unwrap_or_else(|| "Untitled event".to_owned()),
        location: location
            .filter(|location| link_in(location).as_deref() != Some(location.as_str())),
        description: description.filter(|text| !text.is_empty()),
        link,
        alarm: alarm(event),
        tentative,
        free,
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

fn length(event: &Raw, start: Moment) -> Length {
    let end = event.get_end().map(moment);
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
/// out over the whole window is laid out around `now`. A repeat the crate cannot lay out, such as
/// one in a zone it does not know, shows only its first time.
fn times(
    event: &icalendar::CalendarEvent<'_>,
    start: Moment,
    length: Length,
    window: Window,
    now: i64,
) -> Vec<Moment> {
    let bound = |at: i64| {
        icalendar::Tz::UTC
            .timestamp_opt(at, 0)
            .single()
            .unwrap_or_else(|| icalendar::Tz::UTC.timestamp_opt(0, 0).unwrap())
    };
    let reach = reach(length);
    let lay_out = |from: i64| {
        event.get_recurrence().map(|set| {
            set.after(bound(from))
                .before(bound(window.to))
                .all(MOST_PER_EVENT)
        })
    };
    let Ok(mut laid) = lay_out(window.from - reach) else {
        return vec![start];
    };
    if laid.limited
        && let (Some(first), Some(last)) = (laid.dates.first(), laid.dates.last())
    {
        let every = (last.timestamp() - first.timestamp()) / i64::from(MOST_PER_EVENT - 1);
        let from = now - reach - every * i64::from(MOST_PER_EVENT / 4);
        if let Ok(near) = lay_out(from.max(window.from - reach)) {
            laid = near;
        }
    }
    laid.dates
        .into_iter()
        .map(|at| match start {
            Moment::Day(_) => Moment::Day(at.naive_local().date()),
            Moment::Instant(_) => Moment::Instant(at.timestamp()),
        })
        .collect()
}

fn occurrence(uid: &str, details: &Details, when: When) -> Occurrence {
    Occurrence {
        uid: uid.to_owned(),
        title: details.title.clone(),
        location: details.location.clone(),
        description: details.description.clone(),
        link: details.link.clone(),
        when,
        alarm: details.alarm,
        tentative: details.tentative,
        free: details.free,
    }
}

/// One time of a repeating event changed on its own.
fn moved(uid: &str, event: &Raw, window: Window) -> Option<Occurrence> {
    if cancelled(event) {
        return None;
    }
    let start = moment(event.get_start()?);
    let when = when(start, length(event, start))?;
    overlaps(&when, window).then(|| occurrence(uid, &details(event), when))
}

fn parse(text: &str) -> Result<Feed, String> {
    let feed: Feed = text
        .parse()
        .map_err(|error| format!("not an iCalendar feed: {error}"))?;
    Ok(feed)
}

/// Every occurrence in the window, in no particular order.
pub fn occurrences(
    text: &str,
    window: Window,
    now: DateTime<Utc>,
) -> Result<Vec<Occurrence>, String> {
    let feed = parse(text)?;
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
        let mut replaced: HashMap<Moment, &Raw> = HashMap::new();
        for each in overrides {
            if let Some(id) = each.get_recurrence_id() {
                replaced.insert(moment(id), each);
            }
        }
        if let Some(master) = master.filter(|master| !cancelled(master.event()))
            && let Some(start) = master.get_start().map(moment)
        {
            let details = details(master.event());
            let length = length(master.event(), start);
            for time in times(&master, start, length, window, now.timestamp()) {
                if let Some(other) = replaced.remove(&time) {
                    if let Some(found) = moved(&uid, other, window) {
                        out.push(found);
                    }
                    continue;
                }
                if let Some(when) = when(time, length)
                    && overlaps(&when, window)
                {
                    out.push(occurrence(&uid, &details, when));
                }
            }
        }
        for other in replaced.into_values() {
            if let Some(found) = moved(&uid, other, window) {
                out.push(found);
            }
        }
    }
    Ok(out)
}

fn text_of_uid(event: &Raw, index: usize) -> String {
    text(event.get_uid()).unwrap_or_else(|| format!("island-no-uid-{index}"))
}

/// What the feed calls itself, such as a calendar's name, for one added without a name.
pub fn feed_name(text: &str) -> Option<String> {
    parse(text)
        .ok()?
        .get_name()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
}

#[cfg(test)]
#[path = "events_test.rs"]
mod tests;
