//! The holidays followed: each country with its region, categories, color and days, and which of
//! them fall on a day.

use std::sync::Arc;

use chrono::NaiveDate;
use serde::Deserialize;

use super::{
    super::state::Setting,
    colors,
    data::{self, Holiday, Known},
};
use crate::{theme::OVERLAY1, units};

/// Days off by law; the rest are only named.
const FREE: [&str; 2] = ["public", "de_facto"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// The country's own.
    #[default]
    Native,
    English,
}

impl Language {
    pub fn named(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "native" => Some(Self::Native),
            "english" => Some(Self::English),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::English => "english",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holidays {
    pub on: Setting<bool>,
    pub language: Setting<Language>,
    /// The date in the bar takes the color of a day off.
    pub color_date: Setting<bool>,
    pub allow_adding: bool,
    /// The first one's days off are colored in the month.
    pub countries: Vec<Country>,
}

impl Default for Holidays {
    fn default() -> Self {
        Self {
            on: Setting {
                value: true,
                fixed: false,
            },
            language: Setting::default(),
            color_date: Setting {
                value: true,
                fixed: false,
            },
            allow_adding: true,
            countries: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Country {
    pub code: String,
    pub name: String,
    /// From the config rather than added in the panel.
    pub config: bool,
    /// Empty for what the whole country has.
    pub region: Setting<String>,
    pub categories: Setting<Vec<String>>,
    pub color: Setting<&'static str>,
    pub days: Arc<Vec<Holiday>>,
    pub error: Option<String>,
}

pub fn is_free(category: &str) -> bool {
    FREE.contains(&category)
}

/// `De facto` for `de_facto`.
pub fn category_name(category: &str) -> String {
    units::capitalise(&category.replace('_', " "))
}

/// Tells a country from the calendars it is listed among.
pub fn country_key(code: &str) -> String {
    format!("holidays:{code}")
}

impl Country {
    pub fn key(&self) -> String {
        country_key(&self.code)
    }

    pub fn known(&self) -> Option<&'static Known> {
        data::known(&self.code)
    }

    pub fn tint(&self) -> u32 {
        colors::color(self.color.value).unwrap_or(OVERLAY1)
    }

    /// The region's name, if one is picked.
    pub fn region_name(&self) -> Option<&str> {
        let region = &self.region.value;
        if region.is_empty() {
            return None;
        }
        let regions = self.known().map_or(&[][..], |known| &known.regions);
        Some(
            regions
                .iter()
                .find(|(code, _)| code == region)
                .map_or(region, |(_, name)| name),
        )
    }

    fn has(&self, day: &Holiday) -> bool {
        self.categories.value.contains(&day.category)
            && day
                .places
                .as_ref()
                .is_none_or(|places| places.contains(&self.region.value))
    }

    pub fn on(&self, date: NaiveDate) -> impl Iterator<Item = &Holiday> {
        let from = self.days.partition_point(|day| day.on < date);
        self.days[from..]
            .iter()
            .take_while(move |day| day.on == date)
            .filter(|day| self.has(day))
    }

    /// The next day from `date` on that has any.
    pub fn next(&self, date: NaiveDate) -> Option<NaiveDate> {
        let from = self.days.partition_point(|day| day.on < date);
        self.days[from..]
            .iter()
            .find(|day| self.has(day))
            .map(|day| day.on)
    }

    pub fn is_free_on(&self, date: NaiveDate) -> bool {
        self.on(date).any(|day| is_free(&day.category))
    }

    /// Which kinds of holiday the day is there: those giving it off, or else all it has.
    pub fn kinds(&self, date: NaiveDate) -> String {
        let free = self.is_free_on(date);
        let mut kinds = Vec::new();
        for day in self.on(date) {
            let kind = category_name(&day.category);
            if (is_free(&day.category) || !free) && !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
        kinds.join(", ")
    }

    /// What the day is called there, days off first, each once.
    pub fn names(&self, date: NaiveDate, language: Language) -> Vec<&str> {
        let mut days: Vec<&Holiday> = self.on(date).collect();
        days.sort_by_key(|day| !is_free(&day.category));
        let mut names = Vec::new();
        for day in days {
            let name = match (language, &day.english) {
                (Language::English, Some(english)) => english.as_str(),
                _ => day.name.as_str(),
            };
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }
}

impl Holidays {
    /// The color of a day off, as the first country has them.
    pub fn day_off(&self, date: NaiveDate) -> Option<u32> {
        let first = self.countries.first().filter(|_| self.on.value)?;
        first.is_free_on(date).then(|| first.tint())
    }

    /// What the date in the bar is colored on `date`, if that is wanted.
    pub fn date_tint(&self, date: NaiveDate) -> Option<u32> {
        self.day_off(date).filter(|_| self.color_date.value)
    }
}

#[cfg(test)]
#[path = "state_test.rs"]
pub mod tests;
