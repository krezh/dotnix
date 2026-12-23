use std::{collections::BTreeMap, fs, path::PathBuf};

use tracing::debug;

/// The failure each source was last warned about, kept so one that outlasts island is told once.
pub(in crate::features::ai) struct Told {
    path: Option<PathBuf>,
    failures: BTreeMap<String, String>,
}

impl Told {
    pub(in crate::features::ai) fn open(path: Option<PathBuf>) -> Self {
        let failures = path
            .as_deref()
            .and_then(|path| fs::read(path).ok())
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default();
        Self { path, failures }
    }

    pub(in crate::features::ai) fn is_news(&mut self, source: &str, failure: &str) -> bool {
        if self
            .failures
            .get(source)
            .is_some_and(|told| told == failure)
        {
            return false;
        }
        self.failures.insert(source.to_owned(), failure.to_owned());
        self.save();
        true
    }

    pub(in crate::features::ai) fn forget(&mut self, source: &str) {
        if self.failures.remove(source).is_some() {
            self.save();
        }
    }

    fn save(&self) {
        let Some(path) = &self.path else {
            return;
        };
        if let Some(folder) = path.parent() {
            let _ = fs::create_dir_all(folder);
        }
        let saved = serde_json::to_vec(&self.failures)
            .map_err(std::io::Error::from)
            .and_then(|text| fs::write(path, text));
        if let Err(error) = saved {
            debug!("cannot save which failures were told: {error}");
        }
    }
}

#[cfg(test)]
#[path = "told_test.rs"]
mod tests;
