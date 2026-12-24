//! What an event is filed under, the files that go with it, and its own color.

use icalendar::{Component, Event as Raw, EventLike, Property};

use super::{css_colors, values::parameter};
use crate::palette;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub name: String,
    pub link: String,
}

pub fn categories(event: &Raw) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for each in event.get_categories().unwrap_or_default() {
        let each = each.trim();
        if !each.is_empty() && !out.iter().any(|known| known == each) {
            out.push(each.to_owned());
        }
    }
    out
}

/// One held on the web; one inside the feed itself is left out.
fn file(property: &Property) -> Option<File> {
    let link = property.value().trim();
    let (_, rest) = link
        .split_once("://")
        .filter(|(scheme, _)| matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https"))?;
    let path = rest.split(['?', '#']).next()?.trim_end_matches('/');
    let name = parameter(property, "FILENAME")
        .or_else(|| parameter(property, "X-FILENAME"))
        .or_else(|| path.rsplit('/').next())
        .filter(|name| !name.is_empty())?;
    Some(File {
        name: name.to_owned(),
        link: link.to_owned(),
    })
}

pub fn files(event: &Raw) -> Vec<File> {
    event
        .multi_properties()
        .get("ATTACH")
        .into_iter()
        .flatten()
        .filter_map(file)
        .collect()
}

/// `#ff9500`, with or without how clear it is after.
fn hex(value: &str) -> Option<u32> {
    let digits = value.strip_prefix('#')?;
    if !matches!(digits.len(), 6 | 8) {
        return None;
    }
    u32::from_str_radix(digits.get(..6)?, 16).ok()
}

/// The name in island's palette nearest a color: one of its own names, one of CSS's, or `#ff9500`;
/// `None` for a gray.
pub fn nearest(value: &str) -> Option<&'static str> {
    let name = value.trim().to_ascii_lowercase();
    if let Some(known) = palette::named(&name) {
        return Some(known);
    }
    if let Some(color) = hex(&name) {
        return palette::nearest(color);
    }
    let at = css_colors::COLORS
        .binary_search_by_key(&name.as_str(), |(known, _)| known)
        .ok()?;
    palette::nearest(css_colors::COLORS[at].1)
}

pub fn color(event: &Raw) -> Option<&'static str> {
    nearest(event.property_value("COLOR")?)
}

#[cfg(test)]
#[path = "extras_test.rs"]
mod tests;
