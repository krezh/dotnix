use super::*;

fn parse(content: &str) -> Vec<FlakeInput> {
    parse_inputs(content, Path::new("flake.lock")).unwrap()
}

#[test]
fn lists_direct_inputs_and_resolves_follows() {
    let inputs = parse(
        r#"{
                "nodes": {
                    "root": { "inputs": { "zeta": "zeta", "alias": ["zeta"] } },
                    "zeta": {
                        "locked": {
                            "type": "github",
                            "owner": "owner",
                            "repo": "repo",
                            "rev": "abcdef123456",
                            "lastModified": 42
                        }
                    }
                },
                "root": "root",
                "version": 7
            }"#,
    );
    assert_eq!(inputs.len(), 2);
    assert_eq!(inputs[0].name, "alias");
    assert_eq!(inputs[0].follows.as_deref(), Some("zeta"));
    assert_eq!(inputs[0].source, "owner/repo");
    assert_eq!(inputs[1].revision, "abcdef123456");
    assert_eq!(
        inputs[1].remote_url.as_deref(),
        Some("https://github.com/owner/repo.git")
    );
}

#[test]
fn builds_an_explicit_revision_reference() {
    let input = parse(
        r#"{
                "nodes": {
                    "root": { "inputs": { "demo": "demo" } },
                    "demo": {
                        "locked": {
                            "type": "github",
                            "owner": "owner",
                            "repo": "repo",
                            "rev": "abcdef123456"
                        }
                    }
                },
                "root": "root",
                "version": 7
            }"#,
    )
    .remove(0);
    assert_eq!(revision_ref(&input, "v2").unwrap(), "github:owner/repo/v2");
    assert!(revision_ref(&input, "invalid revision").is_err());
}

#[test]
fn a_revision_keeps_how_the_input_is_fetched() {
    let commit = "0123456789abcdef0123456789abcdef01234567";
    let other = "89abcdef0123456789abcdef0123456789abcdef";
    let inputs = parse(&format!(
        r#"{{
                "nodes": {{
                    "root": {{ "inputs": {{ "forge": "forge", "hub": "hub" }} }},
                    "forge": {{
                        "locked": {{
                            "type": "git",
                            "url": "https://example.org/demo",
                            "ref": "refs/heads/main",
                            "submodules": true,
                            "rev": "{commit}"
                        }}
                    }},
                    "hub": {{
                        "locked": {{
                            "type": "github",
                            "owner": "owner",
                            "repo": "repo",
                            "dir": "nix",
                            "rev": "{commit}"
                        }}
                    }}
                }},
                "root": "root",
                "version": 7
            }}"#
    ));
    let forge = revision_ref(&inputs[0], other).unwrap();
    assert!(forge.starts_with("git+https://example.org/demo?submodules=1&ref="));
    assert!(forge.ends_with(&format!("&rev={other}")));
    assert_eq!(
        revision_ref(&inputs[0], "v2").unwrap(),
        "git+https://example.org/demo?submodules=1&ref=v2"
    );
    assert_eq!(
        revision_ref(&inputs[1], "v2").unwrap(),
        "github:owner/repo/v2?dir=nix"
    );
}

#[test]
fn reads_revisions_from_the_flake_remote() {
    let root = std::env::temp_dir().join(format!("molt-input-remote-test-{}", std::process::id()));
    let remote = root.join("remote");
    let flake = root.join("flake");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&remote).unwrap();
    fs::create_dir_all(&flake).unwrap();
    let run_git = |arguments: &[&str]| {
        let output = Command::new(GIT)
            .current_dir(&remote)
            .args(arguments)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    run_git(&["init", "--initial-branch=main"]);
    run_git(&["config", "user.name", "Molt Fixture"]);
    run_git(&["config", "user.email", "molt@example.invalid"]);
    fs::write(remote.join("value"), "first").unwrap();
    run_git(&["add", "value"]);
    run_git(&["commit", "-m", "first remote revision"]);
    let first = run_git(&["rev-parse", "HEAD"]);
    fs::write(remote.join("value"), "second").unwrap();
    run_git(&["commit", "-am", "second remote revision"]);
    let second = run_git(&["rev-parse", "HEAD"]);
    fs::write(
        flake.join("flake.lock"),
        remote_lock_fixture(&format!("file://{}", remote.display()), &second),
    )
    .unwrap();

    let records = history(&flake, "demo", &AtomicBool::new(false)).unwrap();
    assert_eq!(records[0].revision, second);
    assert_eq!(records[0].summary, "second remote revision");
    assert!(records.iter().any(|record| record.revision == first));
    assert!(records[0].flake_ref.ends_with(&records[0].revision));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn restores_only_the_lock_file_written_by_the_update() {
    let root = std::env::temp_dir().join(format!("molt-lock-restore-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let lock = root.join("flake.lock");
    fs::write(&lock, b"old").unwrap();
    let temporary = temporary_lock_path(&lock);
    fs::write(&temporary, b"new").unwrap();
    let update = commit_lock_update(lock.clone(), temporary, Some(b"old".to_vec())).unwrap();
    assert_eq!(fs::read(&lock).unwrap(), b"new");
    restore(&update).unwrap();
    assert_eq!(fs::read(&lock).unwrap(), b"old");

    let temporary = temporary_lock_path(&lock);
    fs::write(&temporary, b"newer").unwrap();
    let update = commit_lock_update(lock.clone(), temporary, Some(b"old".to_vec())).unwrap();
    fs::write(&lock, b"external").unwrap();
    assert!(restore(&update).is_err());
    assert_eq!(fs::read(&lock).unwrap(), b"external");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn refuses_to_overwrite_a_lock_edited_during_the_update() {
    let root = std::env::temp_dir().join(format!("molt-lock-race-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let lock = root.join("flake.lock");
    fs::write(&lock, b"edited").unwrap();
    let temporary = temporary_lock_path(&lock);
    fs::write(&temporary, b"new").unwrap();
    assert!(commit_lock_update(lock.clone(), temporary.clone(), Some(b"old".to_vec())).is_err());
    assert_eq!(fs::read(&lock).unwrap(), b"edited");
    assert!(!temporary.exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn resolves_follows_through_an_intermediate_follows() {
    let inputs = parse(
        r#"{
                "nodes": {
                    "root": { "inputs": { "a": "a", "b": "b", "x": ["a", "alias", "leaf"] } },
                    "a": { "inputs": { "alias": ["b"] } },
                    "b": {
                        "inputs": { "leaf": "leaf" },
                        "locked": { "type": "github", "owner": "o", "repo": "b", "rev": "bbbbbbb" }
                    },
                    "leaf": {
                        "locked": { "type": "github", "owner": "o", "repo": "leaf", "rev": "ccccccc" }
                    }
                },
                "root": "root",
                "version": 7
            }"#,
    );
    let x = inputs.iter().find(|input| input.name == "x").unwrap();
    assert_eq!(x.source, "o/leaf");
}

#[test]
fn chained_updates_undo_to_the_first_lock_unless_edited_outside() {
    let update = |before: &[u8], after: &[u8]| LockUpdate {
        path: PathBuf::from("flake.lock"),
        before: Some(before.to_vec()),
        after: after.to_vec(),
    };
    let chained = update(b"original", b"first").followed_by(update(b"first", b"second"));
    assert_eq!(chained.before.as_deref(), Some(&b"original"[..]));
    assert_eq!(chained.after, b"second");

    // Changing back to the original leaves nothing to undo.
    let reverted = chained.followed_by(update(b"second", b"original"));
    assert!(!reverted.changed());

    let restarted = update(b"original", b"first").followed_by(update(b"edited", b"second"));
    assert_eq!(restarted.before.as_deref(), Some(&b"edited"[..]));
}

fn remote_lock_fixture(url: &str, revision: &str) -> String {
    format!(
        r#"{{
                "nodes": {{
                    "root": {{ "inputs": {{ "demo": "demo" }} }},
                    "demo": {{
                        "locked": {{
                            "type": "git",
                            "url": "{url}",
                            "rev": "{revision}"
                        }},
                        "original": {{
                            "type": "git",
                            "url": "{url}",
                            "ref": "main"
                        }}
                    }}
                }},
                "root": "root",
                "version": 7
            }}"#
    )
}
