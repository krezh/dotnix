use std::collections::BTreeMap;

use serde::Deserializer;
use tracing::level_filters::LevelFilter;
use tracing_subscriber::EnvFilter;

use crate::limits::read_as;

pub const CRATE: &str = "island";
pub const DEFAULT: &str = "info";

pub fn check_level(text: &str) -> Result<LevelFilter, String> {
    text.parse::<LevelFilter>().map_err(|_| {
        format!("'{text}' is not a log level (error, warn, info, debug, trace or off)")
    })
}

/// Reads a setting that says what is logged, kept as it is written.
pub fn spec<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    read_as(deserializer, |text| {
        Spec::parse(text).map(|_| text.to_owned())
    })
}

pub fn targets(name: &str) -> Vec<String> {
    let name = name.replace('-', "_");
    if name == CRATE || name.starts_with("island::") {
        return vec![name];
    }
    vec![
        name.clone(),
        format!("{CRATE}::{name}"),
        format!("{CRATE}::features::{name}"),
    ]
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spec(BTreeMap<String, LevelFilter>);

impl Spec {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut spec = Self::default();
        spec.0.insert(String::new(), LevelFilter::WARN);
        spec.0.insert(CRATE.to_owned(), check_level(DEFAULT)?);
        for part in text
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
        {
            match part.split_once('=') {
                None => {
                    spec.0.insert(CRATE.to_owned(), check_level(part)?);
                }
                Some((name, level)) => spec.set(name.trim(), check_level(level.trim())?),
            }
        }
        Ok(spec)
    }

    pub fn set(&mut self, name: &str, level: LevelFilter) {
        for target in targets(name) {
            self.0.insert(target, level);
        }
    }

    pub fn from_wire(levels: &BTreeMap<String, String>) -> Self {
        let mut spec = Self::default();
        for (name, level) in levels {
            if let Ok(level) = check_level(level) {
                spec.set(name, level);
            }
        }
        spec
    }

    pub fn levels(&self) -> BTreeMap<String, String> {
        self.0
            .iter()
            .map(|(target, level)| (target.clone(), level.to_string()))
            .collect()
    }

    pub fn exactly(levels: &BTreeMap<String, String>) -> Option<Self> {
        levels
            .iter()
            .map(|(target, level)| Some((target.clone(), check_level(level).ok()?)))
            .collect::<Option<BTreeMap<_, _>>>()
            .filter(|levels| levels.contains_key(CRATE))
            .map(Self)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn at(&self, target: &str) -> LevelFilter {
        self.0
            .iter()
            .filter(|(prefix, _)| target.starts_with(prefix.as_str()))
            .max_by_key(|(prefix, _)| prefix.len())
            .map_or(LevelFilter::OFF, |(_, level)| *level)
    }

    pub fn raised<'a>(&'a self, by: impl IntoIterator<Item = &'a Spec>) -> Self {
        let mut all = vec![self];
        all.extend(by);
        let levels = all
            .iter()
            .flat_map(|spec| spec.0.keys())
            .map(|target| {
                let level = all.iter().map(|spec| spec.at(target)).max();
                (target.clone(), level.unwrap_or(LevelFilter::OFF))
            })
            .collect();
        Self(levels)
    }

    pub fn filter(&self) -> Result<EnvFilter, String> {
        let directives: Vec<String> = self
            .0
            .iter()
            .map(|(target, level)| {
                if target.is_empty() {
                    level.to_string()
                } else {
                    format!("{target}={level}")
                }
            })
            .collect();
        EnvFilter::builder()
            .parse(directives.join(","))
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
#[path = "filter_test.rs"]
mod tests;
