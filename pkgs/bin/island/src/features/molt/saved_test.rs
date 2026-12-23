use std::sync::Arc;

use chrono::NaiveDate;
use molt_core::{
    build::{BuildPhase, Target, failure::Failure},
    home::repository::Revision,
    protocol::ActivationMode,
    report::{Report, flow::Msg as ReviewMsg, present::Ink},
    units::Hue,
};
use serde_json::json;

use super::{
    History, Msg, Opened, OpenedBuild, Shelf, Side, Unread, card, compared, counts, day, delta, outcome, output, range,
    revision, view,
};
use crate::features::molt::history::{Entry, Failed, Fate, Saved};

const NOW: i64 = 1_000_000_000;
const DAY: i64 = 86_400;

fn report(target: &str, output: &str, changes: &[(&str, &str)]) -> Report {
    let changes: Vec<_> = changes
        .iter()
        .map(|(status, name)| {
            json!({ "status": status, "name": name, "old": "1", "new": "2", "size": 0 })
        })
        .collect();
    serde_json::from_value(json!({
        "target": target,
        "flake": "host",
        "flake_dir": "/home/user/flake",
        "baseline": "/run/current-system",
        "profile": "/nix/var/nix/profiles/system-4985-link",
        "output": output,
        "changes": changes,
        "paths": [10, 12, 31, 9],
        "sizes": [1000, 1200],
        "operational_impact": { "Ok": ["would restart the following units: sshd.service"] },
        "config": { "Ok": { "changes": [], "store_path_only": [] } },
        "built_in": { "secs": 372, "nanos": 0 },
        "warnings": []
    }))
    .unwrap()
}

fn saved(target: &str, output: &str, ago: i64, changes: &[(&str, &str)]) -> Saved {
    Saved {
        built_at: NOW - ago,
        report: report(target, output, changes),
        fate: Some(Fate::Switched),
        in_store: true,
        generation: Some(4985),
    }
}

fn failed(target: Target, ago: i64) -> Entry {
    Entry::Failed(Failed {
        id: 7,
        failed_at: NOW - ago,
        failure: Arc::new(Failure {
            target,
            flake: "host".to_owned(),
            revision: None,
            phase: BuildPhase::Build,
            error: "error: it broke".to_owned(),
            derivations: vec!["/nix/store/aaa-island-0.1.0.drv".to_owned()],
            log: None,
            warnings: Vec::new(),
            took: None,
        }),
    })
}

/// The shelf with a build that failed since.
fn with_failure() -> History {
    let mut history = shelf();
    let mut entries = history.builds().to_vec();
    entries.insert(0, failed(Target::NixOs, 5));
    history.update(Msg::Read(Ok(entries)));
    history
}

fn opened(history: &History) -> &OpenedBuild {
    match &history.opened {
        Some(Opened::Built(opened)) => opened,
        _ => panic!("no finished build is open"),
    }
}

fn history(builds: Vec<Saved>) -> History {
    let mut history = History::open("thor".to_owned());
    let entries = builds.into_iter().map(Entry::Built).collect();
    history.update(Msg::Read(Ok(entries)));
    history
}

fn shelf() -> History {
    history(vec![
        saved(
            "NixOs",
            "/nix/store/a-system",
            60,
            &[("Upgraded", "firefox")],
        ),
        saved(
            "HomeManager",
            "/nix/store/b-home",
            3 * DAY,
            &[("Added", "jujutsu")],
        ),
        saved(
            "NixOs",
            "/nix/store/c-system",
            20 * DAY,
            &[("Removed", "molt")],
        ),
    ])
}

fn listed_outputs(history: &History) -> Vec<String> {
    history
        .listed()
        .into_iter()
        .map(|index| match &history.builds()[index] {
            Entry::Built(saved) => output(&saved.report),
            Entry::Failed(_) => "failed".to_owned(),
        })
        .collect()
}

#[test]
fn days_group_today_the_week_and_earlier() {
    let today = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
    let on = |day: u32| NaiveDate::from_ymd_opt(2026, 12, day).unwrap();
    assert_eq!(day(on(18), today), "Today");
    assert_eq!(day(on(17), today), "This week");
    assert_eq!(day(on(12), today), "This week");
    assert_eq!(day(on(11), today), "Earlier");
}

#[test]
fn builds_are_listed_under_their_day_newest_first() {
    let shown = view(&shelf(), NOW);
    let groups: Vec<_> = shown
        .groups
        .iter()
        .map(|group| {
            (
                group.heading,
                group.rows.iter().map(|row| row.index).collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(groups.len(), 3);
    assert_eq!(groups[0].1, [0]);
    assert_eq!(groups[1], ("This week", vec![1]));
    assert_eq!(groups[2], ("Earlier", vec![2]));
    assert_eq!(shown.overline, "thor · 3 saved builds");
    assert_eq!(shown.groups[0].rows[0].ago, "1m ago");
    assert_eq!(shown.groups[0].rows[0].target, "NixOS");
}

#[test]
fn a_tab_lists_its_target_and_every_tab_counts_all() {
    let mut history = shelf();
    history.update(Msg::Tab(Some(Target::NixOs)));
    assert_eq!(listed_outputs(&history), ["…-system", "…-system"]);
    let shown = view(&history, NOW);
    let tabs: Vec<_> = shown.tabs.iter().map(|(_, name, n)| (*name, *n)).collect();
    assert_eq!(tabs, [("All", 3), ("NixOS", 2), ("Home Manager", 1)]);
    assert_eq!(shown.tab, 1);
}

#[test]
fn the_filter_keeps_builds_whose_changes_name_the_package() {
    let mut history = shelf();
    history.update(Msg::Query("JuJu".to_owned()));
    assert_eq!(history.listed(), [1]);
    history.update(Msg::Query("nothing-like-it".to_owned()));
    assert!(history.listed().is_empty());
    let shown = view(&history, NOW);
    assert_eq!(shown.nothing, Some("Nothing matches the filter"));
    assert!(shown.side.is_none());
}

#[test]
fn the_first_listed_is_picked_until_another_is() {
    let mut history = shelf();
    assert_eq!(history.picked(), Some(0));
    history.update(Msg::Pick(2));
    assert_eq!(history.picked(), Some(2));
    history.update(Msg::Tab(Some(Target::HomeManager)));
    assert_eq!(history.picked(), Some(1));
    history.update(Msg::Tab(None));
    assert_eq!(history.picked(), Some(2));
}

#[test]
fn an_opened_build_reads_its_saved_report_and_never_activates() {
    let mut history = shelf();
    history.update(Msg::Pick(2));
    history.update(Msg::Open);
    assert_eq!(opened(&history).built_at, NOW - 20 * DAY);
    assert_eq!(opened(&history).review.report.changes[0].name, "molt");
    history.update(Msg::Review(ReviewMsg::Activate(ActivationMode::Switch)));
    assert!(opened(&history).review.activation.is_none());
    history.update(Msg::Review(ReviewMsg::Query("mo".to_owned())));
    assert_eq!(opened(&history).review.query, "mo");
    assert_eq!(opened(&history).generation, Some(4985));
    history.update(Msg::Pick(0));
    assert!(history.opened.is_none());
}

#[test]
fn the_side_tells_the_picked_build() {
    let shown = view(&shelf(), NOW);
    let Some(Side::Built(side)) = shown.side else {
        panic!("a finished build is picked");
    };
    assert_eq!(side.delta, ("+200 B".to_owned(), Ink::Grew));
    assert_eq!(side.range.as_deref(), Some("1000 B → 1.2 kB"));
    let facts: Vec<_> = side
        .facts
        .iter()
        .map(|(name, value, _)| (*name, value.as_str()))
        .collect();
    assert_eq!(facts[0], ("Paths", "+31 · −9"));
    assert_eq!(facts[2], ("Took", "6m"));
    assert_eq!(facts[3], ("Outcome", "Switched"));
    assert_eq!(facts[4], ("Revision", "—"));
    assert_eq!(facts[5], ("Compared with", "Generation 4985"));
    assert_eq!(facts[6], ("Output", "…-system"));
    assert_eq!(side.services[0].action, "Restart");
    assert_eq!(side.services[0].units, "sshd.service");
    assert!(side.gone.is_none());
    assert!(side.warnings.is_none());
}

#[test]
fn a_build_tells_its_outcome_and_revision() {
    assert_eq!(outcome(Some(Fate::Left)), "Not switched");
    assert_eq!(outcome(Some(Fate::Boot)), "Set for reboot");
    assert_eq!(outcome(None), "—");
    let mut report = report("NixOs", "/nix/store/a-x", &[]);
    report.revision = Some(Revision {
        id: "0b09bd1d9ebf".to_owned(),
        changed: false,
    });
    assert_eq!(revision(report.revision.as_ref()), "0b09bd1d");
    if let Some(revision) = &mut report.revision {
        revision.changed = true;
    }
    assert_eq!(
        revision(report.revision.as_ref()),
        "0b09bd1d · changed"
    );
}

#[test]
fn changes_are_counted_in_their_colors() {
    let report = report(
        "NixOs",
        "/nix/store/a-x",
        &[
            ("Upgraded", "a"),
            ("Upgraded", "b"),
            ("Removed", "c"),
            ("Changed", "d"),
        ],
    );
    assert_eq!(
        counts(&report),
        [
            ("2 upgraded".to_owned(), Hue::Blue),
            (" · ".to_owned(), Hue::Overlay),
            ("1 removed".to_owned(), Hue::Red),
        ]
    );
    let none = self::report("NixOs", "/nix/store/a-x", &[]);
    assert_eq!(counts(&none), [("No changes".to_owned(), Hue::Overlay)]);
}

#[test]
fn an_unchanged_closure_shows_one_size() {
    let mut report = report("NixOs", "/nix/store/a-x", &[]);
    report.sizes = Some((2048, 2048));
    assert_eq!(delta(&report), ("0 B".to_owned(), Ink::Muted));
    assert_eq!(range(&report).as_deref(), Some("2.0 kB"));
    report.baseline = "/nix/store/abc-nixos-system-thor".into();
    assert_eq!(compared(&report, None), "…-nixos-system-thor");
    assert_eq!(compared(&report, Some(7)), "Generation 7");
}

#[test]
fn homes_card_counts_saved_builds_and_the_last_save() {
    let history = shelf();
    assert_eq!(
        card(Some(&history), NOW),
        (
            "3 saved builds · NixOS and Home Manager".to_owned(),
            Some("Last saved 1m ago".to_owned())
        )
    );
    let mut locked = History::open("thor".to_owned());
    locked.update(Msg::Read(Err(Unread::Locked)));
    assert!(matches!(locked.shelf, Shelf::Unread(Unread::Locked)));
    assert_eq!(
        card(Some(&locked), NOW).1.as_deref(),
        Some("Keyring locked")
    );
}

#[test]
fn a_failed_build_is_listed_and_counted_apart() {
    let history = with_failure();
    let shown = view(&history, NOW);
    assert_eq!(shown.overline, "thor · 3 saved builds · 1 failed");
    let row = &shown.groups[0].rows[0];
    assert_eq!(row.changes, [("Build failed".to_owned(), Hue::Red)]);
    assert_eq!(row.package.as_deref(), Some("island-0.1.0"));
    assert_eq!(row.delta, ("—".to_owned(), Ink::Muted));
    assert!(matches!(shown.side, Some(Side::Failed(_))));
    assert_eq!(
        card(Some(&history), NOW + 300),
        (
            "3 saved builds · 1 failed".to_owned(),
            Some("Last build failed 5m ago".to_owned())
        )
    );
}

#[test]
fn a_failed_build_is_found_by_its_package_and_opens_without_a_review() {
    let mut history = with_failure();
    history.update(Msg::Query("Island".to_owned()));
    assert_eq!(history.listed(), [0]);
    history.update(Msg::Open);
    assert!(matches!(history.opened, Some(Opened::Failed(_))));
    assert!(history.review().is_none());
}
