use std::collections::BTreeMap;

use tracing::level_filters::LevelFilter;

use super::{
    entry::{Entry, module, within},
    filter::CRATE,
    words::Said,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Want {
    pub level: Option<LevelFilter>,
    pub modules: Vec<(String, Option<LevelFilter>)>,
    pub text: Option<String>,
}

impl Want {
    pub fn add(&mut self, said: Vec<Said>) {
        for said in said {
            match said {
                Said::Level(level) => self.level = Some(level),
                Said::Module(name, level) => {
                    self.modules.push((module(&name).replace('-', "_"), level));
                }
            }
        }
    }

    pub fn wants(&self, entry: &Entry) -> bool {
        let severe = |level: Option<LevelFilter>| level.is_none_or(|level| entry.level() <= level);
        let asked = if self.modules.is_empty() {
            severe(self.level)
        } else {
            self.modules
                .iter()
                .any(|(name, level)| within(&entry.module, name) && severe(level.or(self.level)))
        };
        asked && self.text.as_ref().is_none_or(|text| mentions(entry, text))
    }

    pub fn raises(&self) -> BTreeMap<String, String> {
        if self.modules.is_empty() {
            return self
                .level
                .map(|level| (CRATE.to_owned(), level.to_string()))
                .into_iter()
                .collect();
        }
        self.modules
            .iter()
            .filter_map(|(name, level)| Some((name.clone(), level.or(self.level)?.to_string())))
            .collect()
    }
}

fn mentions(entry: &Entry, text: &str) -> bool {
    let text = text.to_lowercase();
    let has = |part: &str| part.to_lowercase().contains(&text);
    has(&entry.message)
        || has(&entry.module)
        || entry
            .fields
            .iter()
            .any(|(name, value)| has(&format!("{name}={value}")))
}

#[cfg(test)]
#[path = "want_test.rs"]
mod tests;
