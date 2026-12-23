use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use molt_core::test_support::write_executable_script;

use super::*;

static FIXTURE_ID: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
    log: PathBuf,
    paths: HelperPaths,
}

impl Fixture {
    fn new() -> Self {
        let id = FIXTURE_ID.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "molt-cleanup-helper-test-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let log = root.join("calls");
        let nix_env = root.join("nix-env");
        let nix = root.join("nix");
        let journalctl = root.join("journalctl");
        write_recorder(&nix_env, &log, "nix-env", true);
        write_recorder(&nix, &log, "nix", true);
        write_recorder(&journalctl, &log, "journalctl", true);
        Self {
            paths: HelperPaths {
                profile: root.join("system"),
                store: root.join("store"),
                lock: root.join("lock"),
                nix_env,
                nix,
                journalctl,
                cancellation_directory: root.join("cancel"),
            },
            root,
            log,
        }
    }

    fn calls(&self) -> String {
        fs::read_to_string(&self.log).unwrap_or_default()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn write_recorder(path: &Path, log: &Path, name: &str, succeeds: bool) {
    write_executable_script(
        path,
        &format!(
            "printf '{name} %s\\n' \"$*\" >> '{}'\nexit {}",
            log.display(),
            if succeeds { 0 } else { 7 },
        ),
    );
}

#[test]
fn continues_nix_cleanup_when_journal_cleanup_fails() {
    let fixture = Fixture::new();
    write_recorder(&fixture.paths.journalctl, &fixture.log, "journalctl", false);

    let error = run("f1a-1", true, true, 3, "14d", &fixture.paths).unwrap_err();

    assert!(error.contains("rotating and vacuuming journals"));
    assert!(fixture.calls().contains("nix store gc"));
}

#[test]
fn zero_retention_keeps_current_generation_and_removes_archived_journals() {
    let fixture = Fixture::new();

    run("f1a-2", true, true, 0, "0", &fixture.paths).unwrap();

    let calls = fixture.calls();
    assert!(calls.contains("journalctl --rotate --vacuum-size=1"));
    assert!(calls.contains("nix-env --profile"));
    assert!(calls.contains("--delete-generations +1"));
    assert!(!calls.contains("--delete-generations old"));
}
