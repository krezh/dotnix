//! A failed build's words in History: what failed and in which package, beside the list and opened.

use molt_core::build::{
    BuildPhase,
    failure::Failure,
    present::{WarningsCard, error_summary, failed_title, warnings_card},
    rows::activity_name,
};

use super::{
    history::Failed,
    saved::{Fact, revision, warned, when},
};
use crate::units;

const fn step(phase: BuildPhase) -> &'static str {
    match phase {
        BuildPhase::Evaluate => "Evaluating",
        BuildPhase::Build => "Building",
        BuildPhase::Compare => "Comparing",
    }
}

/// `island-0.1.0`, the package that broke; `None` when none did, such as in evaluation.
pub fn package(failure: &Failure) -> Option<String> {
    failure.derivations.first().map(|path| activity_name(path))
}

/// Whether a package that broke is named like the query, in lower case; anything does for nothing
/// typed.
pub fn names(failure: &Failure, query: &str) -> bool {
    query.is_empty()
        || failure
            .derivations
            .iter()
            .any(|path| activity_name(path).to_lowercase().contains(query))
}

fn facts(failed: &Failed) -> Vec<Fact> {
    let failure = &failed.failure;
    let took = failure
        .took
        .map_or_else(|| "—".to_owned(), |took| units::running(took.as_secs()));
    let mut facts = vec![
        ("Failed", when(failed.failed_at), false),
        ("Ran for", took, false),
        ("Step", step(failure.phase).to_owned(), false),
    ];
    if let Some(package) = package(failure) {
        facts.push(("Package", package, false));
    }
    facts.push(("Revision", revision(failure.revision.as_ref()), true));
    facts
}

/// The picked failed build, beside the list.
pub struct FailedSide {
    pub title: &'static str,
    pub facts: Vec<Fact>,
    pub error: String,
    pub warnings: Option<(String, &'static str)>,
}

pub fn side(failed: &Failed) -> FailedSide {
    let failure = &failed.failure;
    FailedSide {
        title: failed_title(failure.phase),
        facts: facts(failed),
        error: error_summary(&failure.error).to_owned(),
        warnings: warned(failure.warnings.len()),
    }
}

pub struct LogCard<'a> {
    /// `Build log · island-0.1.0`.
    pub title: String,
    /// Said when only its end was kept.
    pub note: Option<String>,
    pub text: &'a str,
}

/// A failed build opened from History.
pub struct FailedView<'a> {
    pub overline: String,
    pub title: String,
    pub facts: Vec<Fact>,
    pub log: Option<LogCard<'a>>,
    pub error: &'a str,
    /// `None` beside a log when nix warned of nothing.
    pub warnings: Option<WarningsCard>,
}

pub fn opened(failed: &Failed, now: i64) -> FailedView<'_> {
    let failure = &failed.failure;
    let log = failure.log.as_ref().map(|log| LogCard {
        title: format!("Build log · {}", package(failure).unwrap_or_default()),
        note: (log.skipped > 0).then(|| {
            format!(
                "Last {} lines; {} earlier {} not kept",
                log.text.lines().count(),
                log.skipped,
                if log.skipped == 1 {
                    "line was"
                } else {
                    "lines were"
                }
            )
        }),
        text: &log.text,
    });
    let warnings = (log.is_none() || !failure.warnings.is_empty()).then(|| WarningsCard {
        empty: failure.warnings.is_empty().then_some("No warnings"),
        copy: None,
        ..warnings_card(&failure.warnings, true)
    });
    FailedView {
        overline: format!("Failed build · {}", when(failed.failed_at)),
        title: format!(
            "{} · {} {}",
            failure.target.name(),
            failed_title(failure.phase).to_lowercase(),
            units::ago(now - failed.failed_at)
        ),
        facts: facts(failed),
        log,
        error: error_summary(&failure.error),
        warnings,
    }
}

#[cfg(test)]
#[path = "failed_test.rs"]
mod tests;
