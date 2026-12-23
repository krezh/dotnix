//! Following countries: from the config first, then those added in the panel, and what the panel
//! asks to change. What the config sets wins and stays; the rest is what was last picked.

use std::sync::Arc;

use tracing::warn;

use super::{
    super::{state::Setting, store as prefs},
    colors,
    data::{self, Known},
    settings::{CountrySetting, Settings},
    state::{Country, Holidays, Language, is_free},
    store::{self, Change, Row},
};

pub enum Ask {
    Show(bool),
    Language(Language),
    ColorDate(bool),
    /// By its code, as the rest are.
    Add(String, &'static str),
    /// Only one added in the panel.
    Remove(String),
    /// Empty for what the whole country has.
    Region(String, String),
    /// A category shown or not.
    Category(String, String, bool),
    Color(String, &'static str),
}

/// Days off, or everything where a country tells none apart.
fn usual(known: &Known) -> Vec<String> {
    let free: Vec<String> = known
        .categories
        .iter()
        .filter(|category| is_free(category))
        .cloned()
        .collect();
    if free.is_empty() {
        known.categories.clone()
    } else {
        free
    }
}

fn country(
    known: &Known,
    index: usize,
    config: Option<&CountrySetting>,
    picked: Option<&Row>,
) -> Country {
    let (days, error) = match data::read(&known.code) {
        Ok(days) => (days, None),
        Err(error) => {
            warn!("{error}");
            (Vec::new(), Some(error))
        }
    };
    // A newer library may no longer have what was picked.
    let region = picked
        .and_then(|row| row.region.clone())
        .filter(|region| known.regions.iter().any(|(code, _)| code == region));
    let categories = picked.and_then(|row| row.categories.clone()).map(|picked| {
        let mut kept = picked;
        kept.retain(|category| known.categories.contains(category));
        kept
    });
    Country {
        code: known.code.clone(),
        name: known.name.clone(),
        config: config.is_some(),
        region: Setting::of(
            config.and_then(|config| config.region.clone()),
            region,
            String::new,
        ),
        categories: Setting::of(
            config.and_then(|config| config.categories.clone()),
            categories,
            || usual(known),
        ),
        color: Setting::of(
            config.and_then(|config| colors::named(config.color.as_deref()?)),
            picked.and_then(|row| colors::named(row.color.as_deref()?)),
            || colors::nth(index),
        ),
        days: Arc::new(days),
        error,
    }
}

fn countries(settings: &Settings, allow_adding: bool, rows: &[Row]) -> Vec<Country> {
    let mut all: Vec<Country> = Vec::new();
    for config in &settings.countries {
        let Some(known) = data::known(&config.country) else {
            warn!("cannot show the holidays of {}: not known", config.country);
            continue;
        };
        let picked = rows.iter().find(|row| row.country == known.code);
        all.push(country(known, all.len(), Some(config), picked));
    }
    for row in rows.iter().filter(|row| row.added && allow_adding) {
        if all.iter().any(|each| each.code == row.country) {
            continue;
        }
        if let Some(known) = data::known(&row.country) {
            all.push(country(known, all.len(), None, Some(row)));
        }
    }
    all
}

/// `allow_adding` is whether calendars can be added, which holidays follow unless told otherwise.
pub fn follow(settings: &Settings, allow_adding: bool) -> Holidays {
    let kept = |key| {
        prefs::pref(key).unwrap_or_else(|error| {
            warn!("{error}");
            None
        })
    };
    let flag = |key| kept(key).map(|on| on != "off");
    let rows = store::rows().unwrap_or_else(|error| {
        warn!("{error}");
        Vec::new()
    });
    let allow_adding = settings.allow_adding.unwrap_or(allow_adding);
    Holidays {
        on: Setting::of(settings.enable, flag(store::ON), || true),
        language: Setting::of(
            settings.language(),
            kept(store::LANGUAGE).and_then(|name| Language::named(&name)),
            Language::default,
        ),
        color_date: Setting::of(settings.color_date, flag(store::COLOR_DATE), || true),
        allow_adding,
        countries: countries(settings, allow_adding, &rows),
    }
}

fn save(saved: Result<(), String>) -> bool {
    saved.inspect_err(|error| warn!("{error}")).is_ok()
}

fn save_flag(key: &str, on: bool) -> Result<(), String> {
    prefs::set_pref(key, if on { "on" } else { "off" })
}

/// Does as the panel asks, unless the config says otherwise.
pub fn ask(holidays: &mut Holidays, ask: Ask) {
    let find = |all: &[Country], code: &str| all.iter().position(|each| each.code == code);
    let all = &mut holidays.countries;
    match ask {
        Ask::Show(on) => holidays.on.change(on, |on| save_flag(store::ON, *on)),
        Ask::Language(language) => holidays.language.change(language, |language| {
            prefs::set_pref(store::LANGUAGE, language.name())
        }),
        Ask::ColorDate(on) => holidays
            .color_date
            .change(on, |on| save_flag(store::COLOR_DATE, *on)),
        Ask::Add(code, color) => {
            let Some(known) = data::known(&code).filter(|_| holidays.allow_adding) else {
                return;
            };
            if find(all, &known.code).is_none() && save(store::add(&known.code, color)) {
                let row = Row {
                    color: Some(color.to_owned()),
                    ..Row::default()
                };
                all.push(country(known, all.len(), None, Some(&row)));
            }
        }
        Ask::Remove(code) => {
            if let Some(at) = find(all, &code)
                && !all[at].config
                && save(store::remove(&code))
            {
                all.remove(at);
            }
        }
        Ask::Region(code, region) => {
            if let Some(at) = find(all, &code) {
                all[at].region.change(region, |region| {
                    store::change(&code, &Change::Region(region))
                });
            }
        }
        Ask::Category(code, category, shown) => {
            let Some(at) = find(all, &code) else {
                return;
            };
            let mut categories = all[at].categories.value.clone();
            categories.retain(|each| *each != category);
            if shown {
                categories.push(category);
            }
            if let Some(known) = all[at].known() {
                categories.sort_by_key(|each| known.categories.iter().position(|own| own == each));
            }
            all[at].categories.change(categories, |categories| {
                store::change(&code, &Change::Categories(categories))
            });
        }
        Ask::Color(code, color) => {
            if let Some(at) = find(all, &code) {
                all[at]
                    .color
                    .change(color, |color| store::change(&code, &Change::Color(color)));
            }
        }
    }
}

#[cfg(test)]
#[path = "follow_test.rs"]
mod tests;
