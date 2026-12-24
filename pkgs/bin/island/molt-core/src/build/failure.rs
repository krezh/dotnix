//! What is worth keeping of a build that failed: where it stopped, nix's error, and the end of the
//! failed derivation's build log.

use std::sync::atomic::AtomicBool;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::flow::{Build, Stage};
use super::present::log_tail;
use super::{BuildPhase, Target, derivation_log};
use crate::home::repository::Revision;

/// As many as the build screen shows of a log.
const LOG_LINES: usize = 800;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogTail {
    pub text: String,
    /// How many lines came before it.
    pub skipped: usize,
}

impl LogTail {
    /// `None` for a log with nothing in it.
    fn of(log: &str) -> Option<Self> {
        let (text, skipped) = log_tail(log, LOG_LINES);
        (!text.trim().is_empty()).then(|| Self {
            text: text.to_owned(),
            skipped,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub target: Target,
    pub flake: String,
    /// What the flake was at as the build started, when it could be read.
    pub revision: Option<Revision>,
    /// The step it failed in.
    pub phase: BuildPhase,
    pub error: String,
    /// Failed derivations, the one nix named first.
    pub derivations: Vec<String>,
    /// The first derivation's; `None` when no derivation failed or nix kept no log.
    pub log: Option<LogTail>,
    pub warnings: Vec<String>,
    pub took: Option<Duration>,
}

impl Failure {
    /// `None` unless `build` failed. Its log is not read yet.
    pub fn of(build: &Build) -> Option<Self> {
        let Stage::Failed {
            error, derivations, ..
        } = &build.stage
        else {
            return None;
        };
        Some(Self {
            target: build.target,
            flake: build.flake.clone(),
            revision: build.revision.clone(),
            phase: build.phase,
            error: error.clone(),
            derivations: derivations.clone(),
            log: None,
            warnings: build.warnings.clone(),
            took: build.took,
        })
    }

    /// Asks nix for the first failed derivation's log, which may take a while.
    pub fn read_log(&mut self, cancellation: &AtomicBool) {
        self.log = self
            .derivations
            .first()
            .and_then(|derivation| derivation_log(derivation, cancellation).ok())
            .and_then(|log| LogTail::of(&log));
    }
}

#[cfg(test)]
#[path = "failure_test.rs"]
mod tests;
