//! The holidays island is built with: an index of the countries, and each one's days, read when
//! it is followed.

use std::{fs, path::Path, sync::OnceLock};

use chrono::NaiveDate;
use serde::{Deserialize, Deserializer, de};
use tracing::warn;

const BUNDLED: Option<&str> = option_env!("ISLAND_HOLIDAYS");
/// The most countries a search offers.
const MOST: usize = 4;

#[derive(Debug, Deserialize)]
pub struct Known {
    /// Two letters, such as `SE`.
    pub code: String,
    pub name: String,
    pub categories: Vec<String>,
    /// Each one's code and name.
    pub regions: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Holiday {
    #[serde(deserialize_with = "day")]
    pub on: NaiveDate,
    pub category: String,
    pub name: String,
    /// `None` when it is the same.
    pub english: Option<String>,
    /// The regions that have it, an empty one standing for the whole country; `None` for all.
    pub places: Option<Vec<String>>,
}

fn day<'de, D: Deserializer<'de>>(from: D) -> Result<NaiveDate, D::Error> {
    String::deserialize(from)?
        .parse()
        .map_err(de::Error::custom)
}

fn load(name: &str) -> Result<String, String> {
    let folder = BUNDLED.ok_or("this build of island has no holidays")?;
    let path = Path::new(folder).join(format!("{name}.json"));
    fs::read_to_string(&path).map_err(|error| format!("cannot read {}: {error}", path.display()))
}

/// Every country there is; `None` in a build without holidays.
pub fn index() -> Option<&'static [Known]> {
    static INDEX: OnceLock<Option<Vec<Known>>> = OnceLock::new();
    INDEX
        .get_or_init(|| {
            BUNDLED?;
            load("index")
                .and_then(|text| {
                    serde_json::from_str(&text)
                        .map_err(|error| format!("cannot read the holidays: {error}"))
                })
                .inspect_err(|error| warn!("{error}"))
                .ok()
        })
        .as_deref()
}

pub fn known(code: &str) -> Option<&'static Known> {
    index()?
        .iter()
        .find(|known| known.code.eq_ignore_ascii_case(code.trim()))
}

/// Every holiday of the country, in order.
pub fn read(code: &str) -> Result<Vec<Holiday>, String> {
    serde_json::from_str(&load(code)?)
        .map_err(|error| format!("cannot read the holidays of {code}: {error}"))
}

/// The countries `query` may mean, the likeliest first, without those in `taken`.
pub fn matches(query: &str, taken: &[&str]) -> Vec<&'static Known> {
    let query = query.trim().to_lowercase();
    let Some(index) = index().filter(|_| !query.is_empty()) else {
        return Vec::new();
    };
    let mut found: Vec<(u8, &Known)> = index
        .iter()
        .filter(|known| !taken.contains(&known.code.as_str()))
        .filter_map(|known| {
            let name = known.name.to_lowercase();
            let rank = if known.code.to_lowercase() == query || name == query {
                0
            } else if name.starts_with(&query) {
                1
            } else if name.contains(&query) {
                2
            } else {
                return None;
            };
            Some((rank, known))
        })
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    found
        .into_iter()
        .map(|(_, known)| known)
        .take(MOST)
        .collect()
}

#[cfg(test)]
#[path = "data_test.rs"]
mod tests;
