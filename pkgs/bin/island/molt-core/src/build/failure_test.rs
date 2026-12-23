use std::path::PathBuf;

use super::*;
use crate::build::BuildUpdate;
use crate::build::flow::{AfterBuild, Msg};
use crate::config::Config;
use crate::test_support::PlainUnits;

const ERROR: &str = "nix build failed:\nerror: Cannot build '/nix/store/aaa-molt-0.1.0.drv'.\n\
                     Reason: builder failed with exit code 101.";

fn build() -> Build {
    let config = Config {
        flake_dir: PathBuf::from("/nonexistent"),
        home_flake: None,
        nixos_flake: "thor".to_owned(),
        cleanup: Default::default(),
    };
    Build::start(config, Target::NixOs, AfterBuild::Review, 1).0
}

#[test]
fn a_failed_build_keeps_its_error_step_and_revision() {
    let revision = Revision {
        id: "0b09bd1d".to_owned(),
        changed: true,
    };
    let mut build = build();
    assert_eq!(Failure::of(&build), None);
    build.update(
        Msg::Update(1, BuildUpdate::Revision(revision.clone())),
        &PlainUnits,
    );
    build.phase = BuildPhase::Build;
    build.update(
        Msg::Finished(1, Box::new(Err(ERROR.to_owned()))),
        &PlainUnits,
    );
    let failure = Failure::of(&build).unwrap();
    assert_eq!(failure.target, Target::NixOs);
    assert_eq!(failure.phase, BuildPhase::Build);
    assert_eq!(failure.error, ERROR);
    assert_eq!(failure.derivations, ["/nix/store/aaa-molt-0.1.0.drv"]);
    assert_eq!(failure.revision, Some(revision));
    assert!(failure.took.is_some());
}

#[test]
fn a_cancelled_build_is_no_failure() {
    let mut build = build();
    build.update(
        Msg::Finished(1, Box::new(Err(crate::command::CANCELLED.to_owned()))),
        &PlainUnits,
    );
    assert_eq!(Failure::of(&build), None);
}

#[test]
fn only_the_end_of_a_log_is_kept() {
    let log = (1..=LOG_LINES + 2)
        .map(|line| format!("line {line}\n"))
        .collect::<String>();
    let tail = LogTail::of(&log).unwrap();
    assert_eq!(tail.skipped, 2);
    assert!(tail.text.starts_with("line 3\n"));
    assert_eq!(LogTail::of(" \n"), None);
}
