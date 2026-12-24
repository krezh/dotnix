//! The line under a day's name saying what holiday it is and of which kind: the first country's, or
//! the first that has one, then the others' beside it, cut short when they do not fit.

use chrono::NaiveDate;

use super::state::{Country, Holidays};
use crate::{
    features::PanelCx,
    panel::{Block, Item, Lead, Mark, Tint},
    theme::SUBTEXT0,
};

const GLYPH: f32 = 16.0;

/// What the line says: the holiday, its kind and color, and the rest.
#[derive(Debug, PartialEq, Eq)]
struct Words {
    name: String,
    kind: String,
    color: u32,
    rest: String,
}

fn words(holidays: &Holidays, day: NaiveDate) -> Option<Words> {
    let language = holidays.language.value;
    let mut all = holidays
        .countries
        .iter()
        .enumerate()
        .filter(|_| holidays.on.value)
        .filter_map(|(index, country)| {
            let names = country.names(day, language).join(", ");
            (!names.is_empty()).then_some((index, country, names))
        });
    let (index, country, name): (usize, &Country, String) = all.next()?;
    let rest: Vec<String> = (index > 0)
        .then(|| country.name.clone())
        .into_iter()
        .chain(all.map(|(_, country, names)| {
            let kind = country.kinds(day).to_lowercase();
            format!("{} ({kind}): {names}", country.name)
        }))
        .collect();
    Some(Words {
        name,
        kind: country.kinds(day),
        color: if country.is_free_on(day) {
            country.tint()
        } else {
            SUBTEXT0
        },
        rest: rest.join(" · "),
    })
}

/// Whether the day has a line.
pub fn has(holidays: &Holidays, day: NaiveDate) -> bool {
    words(holidays, day).is_some()
}

pub fn line(holidays: &Holidays, day: NaiveDate, p: &PanelCx<'_>) -> Option<Block> {
    let words = words(holidays, day)?;
    Some(Block::Item(
        Item {
            id: format!("calendar-holiday-{day}").into(),
            lead: p.glyph("calendar-holiday").map(|path| Lead {
                mark: Some(Mark::Glyph(path, words.color)),
                size: Some(GLYPH),
                whole: true,
                ..Default::default()
            }),
            title: words.name.into(),
            title_color: Some(words.color),
            tinted: vec![Tint::Chip(words.kind.into(), words.color)],
            detail: words.rest.into(),
            title_first: true,
            ..Default::default()
        },
        Vec::new(),
    ))
}

#[cfg(test)]
#[path = "line_test.rs"]
mod tests;
