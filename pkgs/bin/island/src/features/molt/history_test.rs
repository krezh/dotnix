use std::{fs, os::unix::fs::symlink};

use molt_core::{
    build::{BuildPhase, Target, failure::Failure},
    report::{ChangeStatus, Report, config_diff::ConfigContent},
};
use rusqlite::Connection;
use serde_json::json;

use super::{Fate, MIGRATIONS, generation, list, list_failures, write, write_failure, write_fate};
use crate::{db, testing};

fn report(target: &str, output: &str) -> Report {
    serde_json::from_value(json!({
        "target": target,
        "flake": "/home/user/flake#host",
        "flake_dir": "/home/user/flake",
        "baseline": "/run/current-system",
        "profile": "/nix/var/nix/profiles/system-41-link",
        "output": output,
        "changes": [{
            "status": "Upgraded",
            "name": "firefox",
            "old": "1.0",
            "new": "1.1",
            "size": 2048
        }],
        "paths": [10, 2, 1, 11],
        "sizes": [100, 120],
        "operational_impact": { "Ok": ["restarts sshd"] },
        "config": { "Ok": {
            "changes": [{
                "status": "Changed",
                "path": "/etc/nix/nix.conf",
                "store_name": null,
                "content": { "Text": {
                    "lines": [{ "kind": "Added", "text": "cores = 8" }],
                    "added": 1,
                    "removed": 0
                }}
            }],
            "store_path_only": []
        }},
        "built_in": { "secs": 42, "nanos": 0 },
        "warnings": ["evaluation warning"]
    }))
    .unwrap()
}

fn saved(db: &Connection) -> Vec<(String, String, i64, Report)> {
    let mut statement = db
        .prepare("SELECT target, output, built_at, report FROM builds ORDER BY built_at, id")
        .unwrap();
    statement
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                serde_json::from_str(&row.get::<_, String>(3)?).unwrap(),
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn a_saved_report_reads_back_whole() {
    let db = db::memory(MIGRATIONS);
    write(&db, &report("NixOs", "/nix/store/a-system"), 100, 50).unwrap();
    let rows = saved(&db);
    assert_eq!(rows.len(), 1);
    let (target, output, built_at, back) = &rows[0];
    assert_eq!(target, "nixos");
    assert_eq!(output, "/nix/store/a-system");
    assert_eq!(*built_at, 100);
    assert_eq!(back.target, Target::NixOs);
    assert_eq!(back.changes[0].status, ChangeStatus::Upgraded);
    assert_eq!(back.changes[0].new, "1.1");
    assert_eq!(back.paths, Some((10, 2, 1, 11)));
    assert_eq!(
        back.operational_impact,
        Ok(vec!["restarts sshd".to_owned()])
    );
    assert_eq!(back.built_in.map(|time| time.as_secs()), Some(42));
    let config = back.config.as_ref().unwrap();
    assert!(matches!(
        &config.changes[0].content,
        ConfigContent::Text {
            added: 1,
            removed: 0,
            ..
        }
    ));
}

#[test]
fn builds_list_newest_first_without_unreadable_ones() {
    let db = db::memory(MIGRATIONS);
    write(&db, &report("NixOs", "/nix/store/a-old"), 100, 50).unwrap();
    write(&db, &report("HomeManager", "/nix/store/b-new"), 300, 50).unwrap();
    db.execute(
        "INSERT INTO builds (target, output, built_at, report) VALUES ('nixos', 'c', 200, '{')",
        [],
    )
    .unwrap();
    let listed = list(&db).unwrap();
    let read = listed
        .iter()
        .map(|(at, report, _)| (*at, report.target, report.changes[0].name.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        read,
        [
            (300, Target::HomeManager, "firefox"),
            (100, Target::NixOs, "firefox"),
        ]
    );
}

#[test]
fn the_generation_compared_with_is_the_newest_link_to_it() {
    let dir = testing::scratch("molt-history-generations");
    let closure = dir.join("store-aaa-system");
    let other = dir.join("store-bbb-system");
    fs::create_dir_all(&closure).unwrap();
    fs::create_dir_all(&other).unwrap();
    symlink(&closure, dir.join("system-41-link")).unwrap();
    symlink(&closure, dir.join("system-43-link")).unwrap();
    symlink(&other, dir.join("system-44-link")).unwrap();
    symlink(&closure, dir.join("home-manager-50-link")).unwrap();
    let closure = fs::canonicalize(&closure).unwrap();
    assert_eq!(generation(&dir, "system-", &closure), Some(43));
    assert_eq!(generation(&dir, "home-manager-", &closure), Some(50));
    assert_eq!(generation(&dir, "system-", &dir.join("gone")), None);
}

#[test]
fn rebuilding_an_output_replaces_its_report() {
    let db = db::memory(MIGRATIONS);
    write(&db, &report("NixOs", "/nix/store/a-system"), 100, 50).unwrap();
    write(&db, &report("NixOs", "/nix/store/a-system"), 200, 50).unwrap();
    let rows = saved(&db);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].2, 200);
}

fn fates(db: &Connection) -> Vec<(i64, Option<Fate>)> {
    list(db)
        .unwrap()
        .into_iter()
        .map(|(at, _, fate)| (at, fate))
        .collect()
}

#[test]
fn an_activated_build_keeps_its_fate_when_rebuilt() {
    let db = db::memory(MIGRATIONS);
    let build = report("NixOs", "/nix/store/a-system");
    write(&db, &build, 100, 50).unwrap();
    assert_eq!(fates(&db), [(100, Some(Fate::Left))]);
    write_fate(&db, &build, Fate::Boot, 150).unwrap();
    assert_eq!(fates(&db), [(100, Some(Fate::Boot))]);
    write_fate(&db, &build, Fate::Switched, 160).unwrap();
    write(&db, &build, 200, 50).unwrap();
    assert_eq!(fates(&db), [(200, Some(Fate::Switched))]);
}

#[test]
fn a_fate_told_before_the_save_is_kept() {
    let db = db::memory(MIGRATIONS);
    let build = report("NixOs", "/nix/store/a-system");
    write_fate(&db, &build, Fate::Switched, 110).unwrap();
    write(&db, &build, 100, 50).unwrap();
    assert_eq!(fates(&db), [(100, Some(Fate::Switched))]);
}

#[test]
fn a_build_saved_before_fates_and_revisions_still_reads() {
    let db = db::memory(&MIGRATIONS[..1]);
    db.execute(
        "INSERT INTO builds (target, output, built_at, report) VALUES ('nixos', 'a', 100, ?1)",
        [serde_json::to_string(&report("NixOs", "a")).unwrap()],
    )
    .unwrap();
    db.execute_batch(MIGRATIONS[1]).unwrap();
    assert_eq!(fates(&db), [(100, None)]);
    assert!(list(&db).unwrap()[0].1.revision.is_none());
}

#[test]
fn only_the_newest_of_each_target_are_kept() {
    let db = db::memory(MIGRATIONS);
    for (at, output) in [(1, "a"), (2, "b"), (3, "c")] {
        write(&db, &report("NixOs", output), at, 2).unwrap();
    }
    write(&db, &report("HomeManager", "h"), 0, 2).unwrap();
    let kept = saved(&db)
        .into_iter()
        .map(|(target, output, ..)| (target, output))
        .collect::<Vec<_>>();
    assert_eq!(
        kept,
        [
            ("home-manager".to_owned(), "h".to_owned()),
            ("nixos".to_owned(), "b".to_owned()),
            ("nixos".to_owned(), "c".to_owned()),
        ]
    );
}

fn failure(target: Target, error: &str) -> Failure {
    Failure {
        target,
        flake: "thor".to_owned(),
        revision: None,
        phase: BuildPhase::Build,
        error: error.to_owned(),
        derivations: vec!["/nix/store/a-molt.drv".to_owned()],
        log: None,
        warnings: Vec::new(),
        took: None,
    }
}

#[test]
fn failures_are_pruned_by_target_and_leave_builds_alone() {
    let db = db::memory(MIGRATIONS);
    write(&db, &report("NixOs", "a"), 0, 50).unwrap();
    for (at, error) in [(1, "first"), (2, "second"), (3, "third")] {
        write_failure(&db, &failure(Target::NixOs, error), at, 2).unwrap();
    }
    let home = failure(Target::HomeManager, "home");
    write_failure(&db, &home, 0, 2).unwrap();
    let kept = list_failures(&db)
        .unwrap()
        .iter()
        .map(|failed| (*failed.failure).clone())
        .collect::<Vec<_>>();
    assert_eq!(
        kept,
        [
            failure(Target::NixOs, "third"),
            failure(Target::NixOs, "second"),
            home,
        ]
    );
    assert_eq!(saved(&db).len(), 1);
}
