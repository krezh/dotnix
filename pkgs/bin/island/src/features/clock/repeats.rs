//! When a repeating event happens, laid out by the `rrule` crate. The crate knows only IANA's zones
//! and one zone at a time, so everything is laid out by wall time, written as if it were UTC, and
//! each time is then placed in the event's zone.

use chrono::{DateTime, NaiveDateTime, NaiveTime, TimeZone};
use icalendar::{
    CalendarDateTime, CalendarEvent, Component, DatePerhapsTime, Property, RRuleSet, Tz,
};

use super::{
    cadence::{self, Cadence},
    zones::{self, Zone, Zones, rule_on_wall, tzid, written},
};

pub struct Repeats {
    pub set: RRuleSet,
    pub cadence: Cadence,
    zone: Zone,
}

impl Repeats {
    /// `None` for an event that happens once, or whose rule the crate cannot read.
    pub fn of(event: &CalendarEvent<'_>, zones: &Zones) -> Option<Self> {
        let raw = event.event();
        let rule = raw.property_value("RRULE");
        if rule.is_none() && !raw.multi_properties().contains_key("RDATE") {
            return None;
        }
        let begins = raw.get_start()?;
        let whole_days = matches!(begins, DatePerhapsTime::Date(_));
        let (zone, start) = match begins {
            DatePerhapsTime::Date(day) => (
                event.calendar_tz().map_or(Zone::Here, |tz| zones.get(tz)),
                day.and_time(NaiveTime::MIN),
            ),
            DatePerhapsTime::DateTime(CalendarDateTime::Utc(at)) => {
                (Zone::Named(chrono_tz::UTC), at.naive_utc())
            }
            DatePerhapsTime::DateTime(CalendarDateTime::Floating(wall)) => {
                (zones.floating().clone(), wall)
            }
            DatePerhapsTime::DateTime(CalendarDateTime::WithTimezone { date_time, tzid }) => {
                (zones.get(&tzid), date_time)
            }
        };
        let first = written(start);
        let mut lines = vec![format!("DTSTART:{first}")];
        let mut ended = false;
        let cadence = if let Some(rule) = rule {
            let rule = rule_on_wall(rule, |at| zone.wall(at));
            ended = ends_before(&rule, &first);
            lines.push(format!("RRULE:{rule}"));
            cadence::of(&rule, start.date())
        } else {
            lines.push(format!("RDATE:{}", written(start)));
            Cadence::endless("On set dates")
        };
        for key in ["RDATE", "EXDATE"] {
            for property in raw.multi_properties().get(key).into_iter().flatten() {
                for mut wall in walls(property, &zone, zones, start.time()) {
                    if whole_days {
                        wall = wall.date().and_time(NaiveTime::MIN);
                    }
                    lines.push(format!("{key}:{}", written(wall)));
                }
            }
        }
        let set = lines.join("\n").parse().or_else(|_| {
            if let Some(rule) = lines.get_mut(1) {
                *rule = format!("RDATE:{first}");
            }
            if ended {
                lines.push(format!("EXDATE:{first}"));
            }
            lines.join("\n").parse()
        });
        Some(Self {
            set: set.ok()?,
            cadence,
            zone,
        })
    }

    /// An instant as the set has it.
    pub fn bound(&self, instant: i64) -> DateTime<Tz> {
        Tz::UTC.from_utc_datetime(&self.zone.wall(instant))
    }

    /// The instant of one of the set's times.
    pub fn instant(&self, at: DateTime<Tz>) -> i64 {
        self.zone.instant(at.naive_utc())
    }
}

fn ends_before(rule: &str, first: &str) -> bool {
    rule.split(';')
        .find_map(|part| part.strip_prefix("UNTIL="))
        .and_then(|until| {
            let until = until.trim_end_matches('Z');
            let same = until.len().min(first.len());
            Some(until.get(..same)? < first.get(..same)?)
        })
        .unwrap_or(false)
}

/// The times a property lists, as clocks in `zone` show them. A whole day stands for the event's
/// time on it, and a period for its start.
fn walls(property: &Property, zone: &Zone, zones: &Zones, at: NaiveTime) -> Vec<NaiveDateTime> {
    let named = tzid(property).map(|name| zones.get(name));
    property
        .value()
        .split(',')
        .filter_map(|value| {
            let value = value.split('/').next()?.trim();
            if let Some(day) = zones::day(value) {
                return Some(day.and_time(at));
            }
            let wall = zones::wall(value)?;
            if value.ends_with('Z') {
                return Some(zone.wall(wall.and_utc().timestamp()));
            }
            Some(match &named {
                Some(named) if named != zone => zone.wall(named.instant(wall)),
                _ => wall,
            })
        })
        .collect()
}
