//! The time zones a feed names: IANA's names, Windows' own, and the ones it describes itself in
//! `VTIMEZONE` blocks.

use std::{collections::HashMap, sync::Arc};

use chrono::{DateTime, Duration, Local, NaiveDate, NaiveDateTime, TimeZone};
use chrono_tz::Tz;
use icalendar::{Calendar as Feed, CalendarComponent, Component, Property, RRuleSet};

use super::{values::unquoted, windows_zones};

const WALL: &str = "%Y%m%dT%H%M%S";
const INSTANT: &str = "%Y%m%dT%H%M%SZ";

/// More changes are not read from one part of a described zone; one a year since 1601, where
/// Windows starts its own, fits.
const MOST_CHANGES: u16 = 2_000;

/// How far past the window a described zone is laid out, in seconds.
const BEYOND: i64 = 400 * 86_400;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Zone {
    Named(Tz),
    /// In order of when they happen, at least one.
    Described(Arc<[Change]>),
    /// This machine's.
    Here,
}

/// Clocks moving from one offset from UTC to another, in seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Change {
    at: i64,
    before: i64,
    after: i64,
}

/// The first of two instants with this wall time, and for one clocks skip, as if they had not.
fn instant_in(zone: &impl TimeZone, wall: NaiveDateTime) -> i64 {
    zone.from_local_datetime(&wall)
        .earliest()
        .or_else(|| {
            zone.from_local_datetime(&(wall + Duration::hours(1)))
                .earliest()
        })
        .map_or_else(|| wall.and_utc().timestamp(), |at| at.timestamp())
}

fn wall_at(seconds: i64) -> NaiveDateTime {
    DateTime::from_timestamp(seconds, 0)
        .unwrap_or_default()
        .naive_utc()
}

impl Zone {
    pub fn instant(&self, wall: NaiveDateTime) -> i64 {
        match self {
            Zone::Named(zone) => instant_in(zone, wall),
            Zone::Here => instant_in(&Local, wall),
            Zone::Described(changes) => {
                let wall = wall.and_utc().timestamp();
                let past =
                    changes.partition_point(|each| each.at + each.before.max(each.after) <= wall);
                wall - offset(changes, past)
            }
        }
    }

    pub fn wall(&self, instant: i64) -> NaiveDateTime {
        let at = DateTime::from_timestamp(instant, 0).unwrap_or_default();
        match self {
            Zone::Named(zone) => at.with_timezone(zone).naive_local(),
            Zone::Here => at.with_timezone(&Local).naive_local(),
            Zone::Described(changes) => {
                let past = changes.partition_point(|each| each.at <= instant);
                wall_at(instant + offset(changes, past))
            }
        }
    }
}

/// The offset once the first `past` changes have happened.
fn offset(changes: &[Change], past: usize) -> i64 {
    match past.checked_sub(1) {
        Some(last) => changes[last].after,
        None => changes.first().map_or(0, |first| first.before),
    }
}

/// The zones of one feed.
pub struct Zones {
    described: HashMap<String, Zone>,
    floating: Zone,
}

impl Zones {
    /// Those it describes are laid out until a while after `to`.
    pub fn read(feed: &Feed, to: i64) -> Self {
        let mut zones = HashMap::new();
        for component in &feed.components {
            let CalendarComponent::Other(block) = component else {
                continue;
            };
            if block.component_kind() != "VTIMEZONE" {
                continue;
            }
            let Some(name) = block.property_value("TZID").map(unquoted) else {
                continue;
            };
            if named(name).is_some() {
                continue;
            }
            let zone = block
                .property_value("X-LIC-LOCATION")
                .and_then(named)
                .map(Zone::Named)
                .or_else(|| described(block, to + BEYOND));
            if let Some(zone) = zone {
                zones.insert(name.to_owned(), zone);
            }
        }
        let mut zones = Self {
            described: zones,
            floating: Zone::Here,
        };
        if let Some(name) = feed.get_timezone() {
            zones.floating = zones.get(name);
        }
        zones
    }

    /// The zone of times that name none: the feed's own, or else this machine's.
    pub fn floating(&self) -> &Zone {
        &self.floating
    }

    /// The zone a `TZID` stands for; this machine's, for one nothing says anything about.
    pub fn get(&self, tzid: &str) -> Zone {
        named(tzid)
            .map(Zone::Named)
            .or_else(|| self.described.get(unquoted(tzid)).cloned())
            .unwrap_or(Zone::Here)
    }
}

pub fn tzid(property: &Property) -> Option<&str> {
    property
        .params()
        .get("TZID")
        .map(|parameter| unquoted(parameter.value()))
}

/// An IANA name, also behind a prefix such as `/mozilla.org/20050126_1/`, or one of Windows'.
fn named(tzid: &str) -> Option<Tz> {
    let name = unquoted(tzid);
    if let Ok(zone) = name.parse() {
        return Some(zone);
    }
    if name.starts_with('/') {
        return name
            .match_indices('/')
            .find_map(|(at, _)| name[at + 1..].parse().ok());
    }
    windows_zones::ZONES
        .binary_search_by_key(&name, |(windows, _)| windows)
        .ok()
        .and_then(|at| windows_zones::ZONES[at].1.parse().ok())
}

/// Such as `+0100` or `-083015`, in seconds.
fn utc_offset(value: &str) -> Option<i64> {
    let value = value.trim();
    let (sign, digits) = match value.as_bytes().first()? {
        b'+' => (1, &value[1..]),
        b'-' => (-1, &value[1..]),
        _ => return None,
    };
    if !matches!(digits.len(), 4 | 6) || !digits.bytes().all(|each| each.is_ascii_digit()) {
        return None;
    }
    let part = |at: usize| {
        digits
            .get(at..at + 2)
            .map_or(Some(0), |two| two.parse().ok())
    };
    Some(sign * (part(0)? * 3_600 + part(2)? * 60 + part(4)?))
}

fn described(block: &impl Component, to: i64) -> Option<Zone> {
    let mut changes: Vec<Change> = block
        .components()
        .iter()
        .filter(|part| matches!(part.component_kind().as_str(), "STANDARD" | "DAYLIGHT"))
        .filter_map(|part| part_changes(part, to))
        .flatten()
        .collect();
    changes.sort_unstable();
    changes.dedup();
    (!changes.is_empty()).then(|| Zone::Described(changes.into()))
}

fn part_changes(part: &impl Component, to: i64) -> Option<Vec<Change>> {
    let before = utc_offset(part.property_value("TZOFFSETFROM")?)?;
    let after = utc_offset(part.property_value("TZOFFSETTO")?)?;
    let start = wall(part.property_value("DTSTART")?)?;
    let mut walls = vec![start];
    if let Some(rule) = part.property_value("RRULE") {
        let rule = rule_on_wall(rule, |instant| wall_at(instant + before));
        let set = format!("DTSTART:{}\nRRULE:{rule}", written(start)).parse::<RRuleSet>();
        if let Ok(set) = set {
            let to = icalendar::Tz::UTC.from_utc_datetime(&wall_at(to));
            let laid = set.before(to).all(MOST_CHANGES);
            walls.extend(laid.dates.into_iter().map(|at| at.naive_utc()));
        }
    }
    let more = part.multi_properties().get("RDATE");
    walls.extend(
        more.into_iter()
            .flatten()
            .flat_map(|property| property.value().split(','))
            .filter_map(wall),
    );
    Some(
        walls
            .into_iter()
            .map(|wall| Change {
                at: wall.and_utc().timestamp() - before,
                before,
                after,
            })
            .collect(),
    )
}

/// Such as `20261224`.
pub fn day(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value.trim(), "%Y%m%d").ok()
}

/// Such as `20261224T150000`, with or without the `Z` of an instant.
pub fn wall(value: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(value.trim().trim_end_matches('Z'), WALL).ok()
}

/// A wall time as if it were UTC.
pub fn written(wall: NaiveDateTime) -> String {
    wall.format(INSTANT).to_string()
}

/// A repeat rule for wall times written as if they were UTC: what it says of its end, an instant
/// or a whole day, moved to match.
pub fn rule_on_wall(rule: &str, to_wall: impl Fn(i64) -> NaiveDateTime) -> String {
    let parts: Vec<String> = rule
        .split(';')
        .map(|part| {
            let Some((_, until)) = part
                .split_once('=')
                .filter(|(name, _)| name.trim().eq_ignore_ascii_case("UNTIL"))
            else {
                return part.to_owned();
            };
            let until = until.trim();
            let end = match wall(until) {
                Some(at) if until.ends_with('Z') => to_wall(at.and_utc().timestamp()),
                Some(at) => at,
                None => return format!("UNTIL={until}T235959Z"),
            };
            format!("UNTIL={}", written(end))
        })
        .collect();
    parts.join(";")
}

#[cfg(test)]
#[path = "zones_test.rs"]
mod tests;
