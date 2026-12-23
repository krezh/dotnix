use super::*;
#[test]
fn tracks_nix_internal_json_progress() {
    let mut tracker = NixProgressTracker::default();
    tracker
            .update(
                r#"@nix {"action":"msg","level":3,"msg":"fetching \u001b[35;1mgit\u001b[0m input '\u001b[35;1mgit+file:///dotnix\u001b[0m'"}"#,
            )
            .unwrap();
    let fetches = tracker.snapshot().flake_fetches;
    assert_eq!(fetches.len(), 1);
    assert_eq!(fetches[0].input, "git+file:///dotnix");
    assert!(fetches[0].finished.is_none());
    assert!(tracker
            .update(
                r#"@nix {"action":"msg","level":3,"msg":"fetching git input 'git+file:///dotnix'"}"#,
            )
            .is_none());
    tracker
            .update(
                r#"@nix {"action":"start","id":0,"level":4,"text":"evaluating derivation 'git+file:///dotnix#nixosConfigurations.thor.config.system.build.toplevel'","type":0}"#,
            )
            .unwrap();
    assert!(tracker.snapshot().items.is_empty());
    // The first activity to stop after the fetch began closes it, even an untracked one.
    tracker.update(r#"@nix {"action":"stop","id":99}"#).unwrap();
    assert!(tracker.snapshot().flake_fetches[0].finished.is_some());
    assert!(
        tracker
            .update(r#"@nix {"action":"stop","id":99}"#)
            .is_none()
    );
    assert!(tracker
            .update(
                r#"@nix {"action":"start","id":99,"level":5,"text":"copying '/nix/store/hash-source/file' to the store","type":0}"#,
            )
            .is_none());
    tracker.update(r#"@nix {"action":"stop","id":0}"#);
    tracker
            .update(
                r#"@nix {"action":"msg","level":3,"msg":"these derivations will be built:\n  /nix/store/hash-demo-1.0.drv"}"#,
            )
            .unwrap();
    assert!(
        tracker
            .snapshot()
            .planned
            .contains("/nix/store/hash-demo-1.0.drv")
    );
    tracker
            .update(
                r#"@nix {"action":"msg","level":3,"msg":"these 1 paths will be fetched (0.5 MiB download):\n  /nix/store/hash-demo"}"#,
            )
            .unwrap();
    assert!(tracker.snapshot().planned.contains("/nix/store/hash-demo"));
    tracker.update(r#"@nix {"action":"start","id":1,"text":"","type":104}"#);
    tracker
        .update(r#"@nix {"action":"result","id":1,"type":105,"fields":[2,5,0,0]}"#)
        .unwrap();
    let progress = tracker.snapshot();
    assert_eq!((progress.builds.done, progress.builds.expected), (2, 5));

    for event in [
        r#"@nix {"action":"start","id":4,"fields":["/nix/store/hash-demo","https://cache.example"],"text":"fetching demo","type":108}"#,
        r#"@nix {"action":"start","id":5,"parent":4,"fields":["/nix/store/hash-demo"],"text":"copying demo","type":100}"#,
        r#"@nix {"action":"start","id":3,"parent":5,"text":"downloading https://cache.example/demo.nar","type":101}"#,
        r#"@nix {"action":"result","id":3,"type":105,"fields":[512,1024,0,0]}"#,
    ] {
        tracker.update(event).unwrap();
    }
    let progress = tracker.snapshot();
    assert_eq!(
        (progress.downloads.done, progress.downloads.expected),
        (512, 1024)
    );
    assert_eq!(
        (progress.items[0].done, progress.items[0].expected),
        (512, 1024)
    );
    assert_eq!(
        progress.items[0].path.as_deref(),
        Some("/nix/store/hash-demo")
    );
    assert_eq!(
        progress.items[0].detail.as_deref(),
        Some("from cache.example")
    );
    tracker.update(r#"@nix {"action":"stop","id":3}"#);
    assert!(
        tracker
            .snapshot()
            .completed
            .contains_key("/nix/store/hash-demo")
    );

    tracker
            .update(
                r#"@nix {"action":"start","id":2,"fields":["/nix/store/hash-demo-1.0.drv"],"text":"building '/nix/store/hash-demo-1.0.drv'","type":105}"#,
            )
            .unwrap();
    tracker
            .update(
                r#"@nix {"action":"result","id":2,"type":101,"fields":["\u001b[1m\u001b[92mChecking\u001b[0m \u001b[1mnum-complex\u001b[0m v0.4.6"]}"#,
            )
            .unwrap();
    assert_eq!(
        tracker.snapshot().items[0].detail.as_deref(),
        Some("Checking num-complex v0.4.6")
    );
    tracker.update(r#"@nix {"action":"stop","id":2}"#).unwrap();
    let progress = tracker.snapshot();
    assert!(progress.items.is_empty());
    assert!(
        progress
            .completed
            .contains_key("/nix/store/hash-demo-1.0.drv")
    );
}

#[test]
fn tracks_unique_nix_warnings() {
    let mut tracker = NixProgressTracker::default();
    let warning = r#"@nix {"action":"msg","level":1,"raw_msg":"warning: 'system' has been renamed to/replaced by 'stdenv.hostPlatform.system'"}"#;
    tracker.update(warning).unwrap();
    assert!(tracker.update(warning).is_none());
    tracker
            .update(
                r#"@nix {"action":"msg","level":1,"raw_msg":"warning: The option `nix.nixPath' has been renamed to `nix.settings.nix-path'."}"#,
            )
            .unwrap();
    assert_eq!(
        tracker.snapshot().warnings,
        [
            "warning: 'system' has been renamed to/replaced by 'stdenv.hostPlatform.system'",
            "warning: The option `nix.nixPath' has been renamed to `nix.settings.nix-path'.",
        ]
    );
}

#[test]
fn failed_builds_never_count_as_completed() {
    let mut tracker = NixProgressTracker::default();
    for event in [
        r#"@nix {"action":"start","id":2,"fields":["/nix/store/f-demo.drv"],"text":"building","type":105}"#,
        r#"@nix {"action":"msg","level":0,"msg":"\u001b[31;1merror:\u001b[0m builder for '\u001b[35;1m/nix/store/f-demo.drv\u001b[0m' failed with exit code 1"}"#,
    ] {
        tracker.update(event).unwrap();
    }
    tracker.update(r#"@nix {"action":"stop","id":2}"#).unwrap();
    let progress = tracker.snapshot();
    assert!(progress.failed.contains("/nix/store/f-demo.drv"));
    assert!(progress.completed.is_empty());
}
