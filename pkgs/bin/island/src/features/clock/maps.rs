//! Opening where an event is held on a map in the browser.

use super::place::Point;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Maps {
    #[default]
    OpenStreetMap,
    Google,
}

pub const NAMES: [&str; 2] = ["openstreetmap", "google"];

fn encoded(words: &str) -> String {
    let mut query = String::with_capacity(words.len());
    for byte in words.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                query.push(byte as char);
            }
            _ => {
                use std::fmt::Write;
                let _ = write!(query, "%{byte:02X}");
            }
        }
    }
    query
}

/// `59.337600` from its millionths.
fn degrees(millionths: i32) -> String {
    let sign = if millionths < 0 { "-" } else { "" };
    let size = millionths.unsigned_abs();
    format!("{sign}{}.{:06}", size / 1_000_000, size % 1_000_000)
}

impl Maps {
    pub fn named(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "openstreetmap" => Some(Self::OpenStreetMap),
            "google" => Some(Self::Google),
            _ => None,
        }
    }

    /// The exact point when there is one, otherwise a search for the words.
    pub fn link(self, point: Option<Point>, words: Option<&str>) -> Option<String> {
        let point = point.map(|at| (degrees(at.latitude), degrees(at.longitude)));
        Some(match (self, point, words) {
            (Self::OpenStreetMap, Some((latitude, longitude)), _) => format!(
                "https://www.openstreetmap.org/?mlat={latitude}&mlon={longitude}#map=17/{latitude}/{longitude}"
            ),
            (Self::OpenStreetMap, None, words) => format!(
                "https://www.openstreetmap.org/search?query={}",
                encoded(words?)
            ),
            (Self::Google, Some((latitude, longitude)), _) => {
                format!("https://www.google.com/maps/search/?api=1&query={latitude}%2C{longitude}")
            }
            (Self::Google, None, words) => format!(
                "https://www.google.com/maps/search/?api=1&query={}",
                encoded(words?)
            ),
        })
    }
}

#[cfg(test)]
#[path = "maps_test.rs"]
mod tests;
