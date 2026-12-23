//! When an event is by the clocks of the time zone it was set in, where those differ from this
//! machine's.

use chrono::NaiveDateTime;
use icalendar::{Component, Event as Raw};

use super::{
    events::When,
    zones::{Zone, Zones, tzid},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Abroad {
    /// A city, or for a zone not named for one, the zone's own name.
    pub name: String,
    pub city: bool,
    pub from: NaiveDateTime,
    pub to: NaiveDateTime,
    /// It starts on another day there than here.
    pub other_day: bool,
}

/// `Buenos Aires` from `America/Argentina/Buenos_Aires`; `None` for one such as `Etc/GMT+3`.
fn city(zone: &str) -> Option<String> {
    let (area, _) = zone.split_once('/').filter(|(area, _)| *area != "Etc")?;
    let city = zone.rsplit('/').next().unwrap_or(area);
    Some(city.replace('_', " "))
}

impl Abroad {
    pub fn of(event: &Raw, when: &When, zones: &Zones) -> Option<Self> {
        let When::Span(from, to) = *when else {
            return None;
        };
        let tzid = tzid(event.properties().get("DTSTART")?)?;
        let zone = zones.get(tzid);
        let (there, here) = (zone.wall(from), Zone::Here.wall(from));
        if there == here {
            return None;
        }
        let named = match &zone {
            Zone::Named(zone) => city(zone.name()),
            _ => None,
        };
        Some(Self {
            city: named.is_some(),
            name: named.unwrap_or_else(|| tzid.trim_start_matches("Etc/").to_owned()),
            from: there,
            to: zone.wall(to),
            other_day: there.date() != here.date(),
        })
    }

    /// `15:00 – 16:00 in London`, with its days once they are not the ones here.
    pub fn words(&self) -> String {
        let format = if self.other_day || self.from.date() != self.to.date() {
            "%a %H:%M"
        } else {
            "%H:%M"
        };
        let hours = format!("{} – {}", self.from.format(format), self.to.format(format));
        if self.city {
            format!("{hours} in {}", self.name)
        } else {
            format!("{hours} · {}", self.name)
        }
    }
}

#[cfg(test)]
#[path = "abroad_test.rs"]
mod tests;
