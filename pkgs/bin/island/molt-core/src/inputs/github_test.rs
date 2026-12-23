use super::*;

fn input() -> FlakeInput {
    FlakeInput {
        name: "nixpkgs".to_owned(),
        source: "NixOS/nixpkgs".to_owned(),
        source_kind: "github".to_owned(),
        revision: "aaa".to_owned(),
        last_modified: None,
        follows: None,
        flake_ref: Some("github:NixOS/nixpkgs/aaa".to_owned()),
        remote_url: None,
        remote_ref: Some("nixos-unstable".to_owned()),
    }
}

#[test]
fn activity_becomes_lockable_branch_tips() {
    let activity = serde_json::from_str(&format!(
            r#"[
                {{"after":"bbb","timestamp":"2026-10-12T19:19:15Z","activity_type":"push","actor":{{"login":"nixos-channel-bot"}}}},
                {{"after":"{DELETED}","timestamp":"2026-10-11T00:00:00Z","activity_type":"branch_deletion","actor":null}},
                {{"after":"bbb","timestamp":"2026-10-10T00:00:00Z","activity_type":"branch_creation","actor":null}},
                {{"after":"aaa","timestamp":"2026-10-09T00:00:00Z","activity_type":"pr_merge","actor":null}}
            ]"#
        ))
        .unwrap();
    let records = records_from_activity(activity, &input()).unwrap();
    let summary = records
        .iter()
        .map(|record| (record.revision.as_str(), record.summary.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        summary,
        [
            ("bbb", "Pushed by nixos-channel-bot"),
            ("aaa", "Pull request merged")
        ]
    );
    assert_eq!(records[0].flake_ref, "github:NixOS/nixpkgs/bbb");
}
