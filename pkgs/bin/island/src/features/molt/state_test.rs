use std::sync::Arc;

use molt_core::{
    protocol::ActivationMode,
    report::flow::{Msg, Review},
};

use super::{Report, Updates, changing};

/// A report as island's cache keeps it, in the shape `molt check --json` printed, trimmed to one
/// commit.
const CHECK: &str = r#"{"vcs":"jj","upstream":"trunk","incoming":5,"local":1,"fetched":false,"commits":[{"id":"37aa009e5d23","author":"dextek-bot[bot]","time":1792215431,"summary":"fix(cargo) [island]: Update Rust crate libc (0.2.190 ➔ 0.2.191) (#2273)"}],"watchlist":{"total":1,"ready":0,"prs":[{"pr_number":573942,"repo":"NixOS/nixpkgs","title":"lixPackageSets.lix_2_95.lix: drop unsupported option mimalloc","ready":false,"state":"merged","merge_commit":"982cb8808385d73a10d9b79d7af8829b40d84cdb","branches":[{"name":"master","reached":true,"status":"reached"},{"name":"nixpkgs-unstable","reached":true,"status":"reached"},{"name":"nixos-unstable-small","reached":true,"status":"reached"},{"name":"nixos-unstable","reached":false,"status":"pending","ahead_by":63}]}]}}"#;

#[test]
fn reads_reports_from_before_the_watchlist() {
    let report: Report = serde_json::from_str(r#"{"incoming":2,"local":0}"#).unwrap();
    assert!(report.watchlist.is_none());
    assert_eq!(report.ready(), 0);
}

#[test]
fn sums_up_incoming_changes_and_ready_prs() {
    let mut report: Report = serde_json::from_str(CHECK).unwrap();
    let updates = |report: &Report| Updates {
        report: Some(report.clone()),
        ..Updates::default()
    };
    assert_eq!(updates(&report).summary(), "5 incoming changes");
    if let Some(watchlist) = report.watchlist.as_mut() {
        watchlist.ready = 1;
    }
    assert_eq!(
        updates(&report).summary(),
        "5 incoming changes · 1 watched PR ready"
    );
    report.incoming = 0;
    assert_eq!(updates(&report).summary(), "1 watched PR ready");
}

fn reviewed() -> Updates {
    let report = serde_json::from_value(serde_json::json!({
        "target": "NixOs",
        "flake": "host",
        "flake_dir": "/home/user/flake",
        "baseline": "/run/current-system",
        "profile": "/nix/var/nix/profiles/system-1-link",
        "output": "/nix/store/new-system",
        "changes": [],
        "paths": null,
        "sizes": null,
        "operational_impact": { "Ok": [] },
        "config": { "Ok": { "changes": [], "store_path_only": [] } },
        "built_in": null,
        "warnings": []
    }))
    .unwrap();
    Updates {
        review: Some(Arc::new(Review::open(report, Vec::new()))),
        ..Updates::default()
    }
}

#[test]
fn a_reviewed_build_is_forgotten_unless_it_is_being_switched_to() {
    let mut state = reviewed();
    state.forget_review();
    assert!(state.review.is_none());

    let mut state = reviewed();
    if let Some(review) = changing(&mut state.review) {
        review.cross_host = false;
        assert!(
            review
                .update(Msg::Activate(ActivationMode::Switch))
                .is_some()
        );
    }
    state.forget_review();
    assert!(state.review.is_some());
}

#[test]
fn resumed_switch_keeps_the_build_in_the_panel_and_bubble() {
    use molt_core::{build::present::StepState, report::present};
    use std::time::Instant;

    let report = reviewed().review.unwrap().report.as_ref().clone();
    let review = Review::resumed(report, ActivationMode::Switch);
    let panel = present::view(&review, &super::super::format::IslandUnits);
    let bubble = present::mini(&review, Instant::now()).unwrap();
    assert_eq!(panel.steps.len(), 4);
    assert_eq!(bubble.steps.len(), 4);
    for (index, step) in panel.steps.iter().enumerate() {
        let expected = if index < 3 {
            StepState::Done
        } else {
            StepState::Now
        };
        assert_eq!(step.state, expected);
        assert_eq!(bubble.steps[index].0, expected);
    }
}
