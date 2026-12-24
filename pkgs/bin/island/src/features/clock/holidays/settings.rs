//! `[features.clock.holidays]`: whose holidays the calendar shows and how. Each one left out takes
//! island's default and can be changed in the panel; one set here is fixed.

use serde::Deserialize;

use super::{colors, data, state::Language};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub enable: Option<bool>,
    /// What holidays are called in: `native` or `english`.
    pub language: Option<String>,
    /// The date in the bar takes the color of a day off.
    pub color_date: Option<bool>,
    /// Countries can be added in the panel.
    pub allow_adding: Option<bool>,
    /// The first one's days off are colored in the month.
    pub countries: Vec<CountrySetting>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountrySetting {
    /// Two letters, such as `SE`.
    pub country: String,
    pub region: Option<String>,
    pub categories: Option<Vec<String>>,
    pub color: Option<String>,
}

fn one_of(all: &[&str]) -> String {
    if all.is_empty() {
        "it has none".to_owned()
    } else {
        format!("pick from {}", all.join(", "))
    }
}

impl CountrySetting {
    fn check(&self) -> Result<(), String> {
        let code = self.country.trim();
        if let Some(color) = &self.color
            && colors::named(color).is_none()
        {
            return Err(format!(
                "holidays of {code:?} have color {color:?}; pick one of {}",
                colors::NAMES.join(", ")
            ));
        }
        if data::index().is_none() {
            return Ok(());
        }
        let known = data::known(code)
            .ok_or_else(|| format!("holidays has no country {code:?}; use two letters, as SE"))?;
        if let Some(region) = &self.region
            && !known.regions.iter().any(|(code, _)| code == region)
        {
            let all: Vec<&str> = known
                .regions
                .iter()
                .map(|(code, _)| code.as_str())
                .collect();
            return Err(format!(
                "{} has no region {region:?}; {}",
                known.name,
                one_of(&all)
            ));
        }
        for category in self.categories.iter().flatten() {
            if !known.categories.contains(category) {
                let all: Vec<&str> = known.categories.iter().map(String::as_str).collect();
                return Err(format!(
                    "{} has no {category:?} holidays; {}",
                    known.name,
                    one_of(&all)
                ));
            }
        }
        Ok(())
    }
}

impl Settings {
    pub fn language(&self) -> Option<Language> {
        self.language.as_deref().and_then(Language::named)
    }

    pub fn check(&self) -> Result<(), String> {
        if let Some(name) = &self.language
            && Language::named(name).is_none()
        {
            return Err(format!(
                "holidays.language must be native or english, got {name:?}"
            ));
        }
        for (index, each) in self.countries.iter().enumerate() {
            each.check()?;
            let code = each.country.trim();
            if self.countries[..index]
                .iter()
                .any(|before| before.country.trim().eq_ignore_ascii_case(code))
            {
                return Err(format!("holidays lists {code:?} twice"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
