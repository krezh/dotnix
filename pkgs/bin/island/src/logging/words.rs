use tracing::level_filters::LevelFilter;

use crate::cli::{Line, Mistake, Tone, listed};

use super::names;

#[derive(Debug, PartialEq)]
pub enum Said {
    Level(LevelFilter),
    Module(String, Option<LevelFilter>),
}

fn level(text: &str, levels: &[&str]) -> Result<LevelFilter, Mistake> {
    levels
        .contains(&text)
        .then(|| text.parse().ok())
        .flatten()
        .ok_or_else(|| {
            Mistake::new(
                Line::new()
                    .push(Tone::Strong, text)
                    .plain(" is not a level"),
            )
            .did_you_mean(text, levels.iter().copied())
            .hint(listed("Levels", levels))
        })
}

pub fn read(words: &[String], levels: &[&str]) -> Result<Vec<Said>, Mistake> {
    words
        .iter()
        .flat_map(|word| word.split(','))
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| match part.split_once('=') {
            Some((name, text)) => {
                names::check(name)?;
                Ok(Said::Module(name.to_owned(), Some(level(text, levels)?)))
            }
            None if levels.contains(&part) => level(part, levels).map(Said::Level),
            None => {
                names::check(part)?;
                Ok(Said::Module(part.to_owned(), None))
            }
        })
        .collect()
}
