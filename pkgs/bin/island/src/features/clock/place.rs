//! Where an event is held: its coordinates, and the name and address that go with them.

use icalendar::{Component, Event as Raw};

use super::values::{one_line, parameter, unescaped};

/// In millionths of a degree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub latitude: i32,
    pub longitude: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub name: Option<String>,
    pub address: Option<String>,
    pub point: Option<Point>,
}

impl Place {
    fn some(self) -> Option<Self> {
        (self != Self::default()).then_some(self)
    }

    /// Its name and address on one line, the name left out when the address starts with it.
    pub fn words(&self) -> Option<String> {
        match (&self.name, &self.address) {
            (Some(name), Some(address)) if !address.starts_with(name.as_str()) => {
                Some(format!("{name}, {address}"))
            }
            (name, address) => address.clone().or_else(|| name.clone()),
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "within 180 degrees, so within i32"
)]
fn millionths(degrees: &str, most: f64) -> Option<i32> {
    let degrees: f64 = degrees.trim().parse().ok()?;
    (degrees.abs() <= most).then(|| (degrees * 1e6).round() as i32)
}

/// Such as `59.3293;18.0686`, or with a comma in a `geo:` link.
fn point(value: &str, separator: char) -> Option<Point> {
    let mut parts = value.split(separator);
    Some(Point {
        latitude: millionths(parts.next()?, 90.0)?,
        longitude: millionths(parts.next()?, 180.0)?,
    })
}

fn geo_link(value: &str) -> Option<Point> {
    let value = value.trim();
    let (scheme, rest) = value.split_once(':')?;
    if !scheme.eq_ignore_ascii_case("geo") {
        return None;
    }
    point(rest.split([';', '?']).next()?, ',')
}

/// From Apple's own property.
fn apple(event: &Raw) -> Option<Place> {
    let property = event.properties().get("X-APPLE-STRUCTURED-LOCATION")?;
    let words = |name| one_line(&unescaped(parameter(property, name)?));
    Place {
        name: words("X-TITLE"),
        address: words("X-ADDRESS"),
        point: geo_link(property.value()),
    }
    .some()
}

/// From the first `VLOCATION` that says anything, as RFC 9073 has it.
fn block(event: &Raw) -> Option<Place> {
    event
        .components()
        .iter()
        .filter(|child| child.component_kind() == "VLOCATION")
        .find_map(|child| {
            Place {
                name: child
                    .property_value("NAME")
                    .and_then(|name| one_line(&unescaped(name))),
                address: None,
                point: child.property_value("GEO").and_then(|geo| point(geo, ';')),
            }
            .some()
        })
}

pub fn of(event: &Raw) -> Option<Place> {
    let mut place = apple(event).or_else(|| block(event)).unwrap_or_default();
    place.point = place
        .point
        .or_else(|| point(event.property_value("GEO")?, ';'));
    place.some()
}

#[cfg(test)]
#[path = "place_test.rs"]
mod tests;
