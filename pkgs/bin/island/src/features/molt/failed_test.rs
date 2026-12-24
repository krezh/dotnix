use std::{sync::Arc, time::Duration};

use molt_core::{
    build::{
        BuildPhase, Target,
        failure::{Failure, LogTail},
    },
    home::repository::Revision,
};

use super::{names, opened, side};
use crate::features::molt::history::Failed;

fn failed(phase: BuildPhase, derivations: &[&str], log: Option<LogTail>) -> Failed {
    Failed {
        id: 1,
        failed_at: 1_000_000_000,
        failure: Arc::new(Failure {
            target: Target::NixOs,
            flake: "thor".to_owned(),
            revision: Some(Revision {
                id: "ddeecb0dffff".to_owned(),
                changed: true,
            }),
            phase,
            error: "nix build failed:\nerror: it broke".to_owned(),
            derivations: derivations.iter().map(|&path| path.to_owned()).collect(),
            log,
            warnings: Vec::new(),
            took: Some(Duration::from_secs(150)),
        }),
    }
}

#[test]
fn the_side_tells_what_failed_and_the_package_that_broke() {
    let shown = side(&failed(
        BuildPhase::Build,
        &["/nix/store/aaa-island-0.1.0.drv"],
        None,
    ));
    assert_eq!(shown.title, "Build failed");
    assert_eq!(shown.error, "error: it broke");
    let facts: Vec<_> = shown
        .facts
        .iter()
        .skip(1)
        .map(|(name, value, _)| (*name, value.as_str()))
        .collect();
    assert_eq!(
        facts,
        [
            ("Ran for", "2m"),
            ("Step", "Building"),
            ("Package", "island-0.1.0"),
            ("Revision", "ddeecb0d · changed"),
        ]
    );
    assert!(shown.warnings.is_none());
}

#[test]
fn an_opened_failure_shows_the_end_of_its_log() {
    let log = LogTail {
        text: "one\ntwo".to_owned(),
        skipped: 1204,
    };
    let build = failed(
        BuildPhase::Build,
        &["/nix/store/aaa-island-0.1.0.drv"],
        Some(log),
    );
    let shown = opened(&build, build.failed_at + 300);
    assert_eq!(shown.title, "NixOS · build failed 5m ago");
    let log = shown.log.unwrap();
    assert_eq!(log.title, "Build log · island-0.1.0");
    assert_eq!(
        log.note.as_deref(),
        Some("Last 2 lines; 1204 earlier lines were not kept")
    );
    assert!(shown.warnings.is_none());
}

#[test]
fn an_evaluation_error_has_no_log_or_package() {
    let build = failed(BuildPhase::Evaluate, &[], None);
    let shown = opened(&build, build.failed_at);
    assert_eq!(shown.title, "NixOS · evaluation failed just now");
    assert!(shown.log.is_none());
    assert!(shown.facts.iter().all(|(name, ..)| *name != "Package"));
    assert_eq!(shown.warnings.unwrap().empty, Some("No warnings"));
    assert!(names(&build.failure, ""));
    assert!(!names(&build.failure, "island"));
}
