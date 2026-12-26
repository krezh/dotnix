use super::super::{
    RepositoryKind, check,
    git::{GIT, parse_counts},
    jj::JJ,
    revision, update,
};
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{path::PathBuf, process::Command, sync::atomic::AtomicBool};

static FIXTURE_ID: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
    remote: PathBuf,
    seed: PathBuf,
    local: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let id = FIXTURE_ID.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("molt-repository-test-{}-{id}", std::process::id()));
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        fs::create_dir_all(&root).unwrap();
        let fixture = Self {
            remote: root.join("remote.git"),
            seed: root.join("seed"),
            local: root.join("local"),
            root,
        };
        succeed(
            Command::new(GIT)
                .args(["init", "--bare", "--initial-branch=main"])
                .arg(&fixture.remote),
        );
        succeed(
            Command::new(GIT)
                .args(["init", "--initial-branch=main"])
                .arg(&fixture.seed),
        );
        succeed(
            Command::new(GIT)
                .args(["config", "user.name", "Molt Fixture"])
                .current_dir(&fixture.seed),
        );
        succeed(
            Command::new(GIT)
                .args(["config", "user.email", "molt@example.test"])
                .current_dir(&fixture.seed),
        );
        fs::write(fixture.seed.join("base"), "base\n").unwrap();
        succeed(
            Command::new(GIT)
                .args(["add", "base"])
                .current_dir(&fixture.seed),
        );
        succeed(
            Command::new(GIT)
                .args(["commit", "-m", "base"])
                .current_dir(&fixture.seed),
        );
        succeed(
            Command::new(GIT)
                .arg("remote")
                .arg("add")
                .arg("origin")
                .arg(&fixture.remote)
                .current_dir(&fixture.seed),
        );
        succeed(
            Command::new(GIT)
                .args(["push", "--set-upstream", "origin", "main"])
                .current_dir(&fixture.seed),
        );
        fixture
    }

    fn advance(&self, file: &str, content: &str, message: &str) {
        fs::write(self.seed.join(file), content).unwrap();
        succeed(
            Command::new(GIT)
                .args(["add", file])
                .current_dir(&self.seed),
        );
        succeed(
            Command::new(GIT)
                .args(["commit", "-m", message])
                .current_dir(&self.seed),
        );
        succeed(Command::new(GIT).arg("push").current_dir(&self.seed));
    }

    fn clone_git(&self) {
        succeed(
            Command::new(GIT)
                .arg("clone")
                .arg(&self.remote)
                .arg(&self.local),
        );
    }

    fn clone_jj(&self) {
        succeed(
            Command::new(JJ)
                .args(["git", "clone"])
                .arg(&self.remote)
                .arg(&self.local),
        );
        succeed(
            Command::new(JJ)
                .args(["config", "set", "--repo", "user.name", "Molt Fixture"])
                .current_dir(&self.local),
        );
        succeed(
            Command::new(JJ)
                .args(["config", "set", "--repo", "user.email", "molt@example.test"])
                .current_dir(&self.local),
        );
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

fn succeed(command: &mut Command) {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn cancellation() -> AtomicBool {
    AtomicBool::new(false)
}

#[test]
fn git_update_fast_forwards_an_incoming_commit() {
    let fixture = Fixture::new();
    fixture.clone_git();
    fixture.advance("remote", "remote\n", "remote");

    let status = check(&fixture.local, true, &cancellation()).unwrap();
    assert_eq!(status.kind, RepositoryKind::Git);
    assert_eq!(status.incoming, 1);
    let summaries: Vec<&str> = status
        .commits
        .iter()
        .map(|commit| commit.summary.as_str())
        .collect();
    assert_eq!(summaries, ["remote"]);
    assert!(status.commits[0].time > 0);

    let status = update(&fixture.local, &cancellation()).unwrap();
    assert_eq!(status.incoming, 0);
    assert!(status.commits.is_empty());
    assert_eq!(
        fs::read_to_string(fixture.local.join("remote")).unwrap(),
        "remote\n"
    );
}

#[test]
fn jj_update_rebases_local_work_onto_the_remote_trunk() {
    let fixture = Fixture::new();
    fixture.clone_jj();
    fs::write(fixture.local.join("local"), "local\n").unwrap();
    succeed(
        Command::new(JJ)
            .args(["commit", "-m", "local"])
            .current_dir(&fixture.local),
    );
    fixture.advance("remote", "remote\n", "remote");
    fixture.advance("second", "second\n", "second");

    let status = check(&fixture.local, true, &cancellation()).unwrap();
    assert_eq!(status.kind, RepositoryKind::Jj);
    assert_eq!(status.incoming, 2);
    let summaries: Vec<&str> = status
        .commits
        .iter()
        .map(|commit| commit.summary.as_str())
        .collect();
    assert_eq!(summaries, ["second", "remote"]);
    // The `local` commit, but not the empty working-copy commit `jj commit` leaves on top.
    assert_eq!(status.local, 1);

    let status = update(&fixture.local, &cancellation()).unwrap();
    assert_eq!(status.incoming, 0);
    assert_eq!(
        fs::read_to_string(fixture.local.join("local")).unwrap(),
        "local\n"
    );
    assert_eq!(
        fs::read_to_string(fixture.local.join("remote")).unwrap(),
        "remote\n"
    );
}

#[test]
fn jj_update_refuses_a_conflicting_rebase_without_changing_the_working_copy() {
    let fixture = Fixture::new();
    fixture.clone_jj();
    fs::write(fixture.local.join("base"), "local\n").unwrap();
    succeed(
        Command::new(JJ)
            .args(["commit", "-m", "local"])
            .current_dir(&fixture.local),
    );
    fixture.advance("base", "remote\n", "remote");

    let error = update(&fixture.local, &cancellation()).unwrap_err();
    assert!(error.contains("would introduce jj conflicts"));
    assert_eq!(
        fs::read_to_string(fixture.local.join("base")).unwrap(),
        "local\n"
    );
}

#[test]
fn a_git_revision_tells_tracked_changes_only() {
    let fixture = Fixture::new();
    let clean = revision(&fixture.seed, &cancellation()).unwrap();
    assert_eq!(clean.id.len(), 12);
    assert!(!clean.changed);

    fs::write(fixture.seed.join("untracked"), "new\n").unwrap();
    assert_eq!(revision(&fixture.seed, &cancellation()).unwrap(), clean);

    fs::write(fixture.seed.join("base"), "changed\n").unwrap();
    let changed = revision(&fixture.seed, &cancellation()).unwrap();
    assert_eq!(changed.id, clean.id);
    assert!(changed.changed);
}

#[test]
fn a_jj_revision_is_the_commit_under_the_working_copy() {
    let fixture = Fixture::new();
    succeed(
        Command::new(JJ)
            .args(["git", "clone", "--no-colocate"])
            .arg(&fixture.remote)
            .arg(&fixture.local),
    );
    assert!(!fixture.local.join(".git").exists());
    let base = revision(&fixture.seed, &cancellation()).unwrap();
    assert_eq!(revision(&fixture.local, &cancellation()).unwrap(), base);

    fs::write(fixture.local.join("base"), "changed\n").unwrap();
    let changed = revision(&fixture.local, &cancellation()).unwrap();
    assert_eq!(changed.id, base.id);
    assert!(changed.changed);
}

#[test]
fn parses_git_divergence_counts_strictly() {
    assert_eq!(parse_counts("2\t5", "fixture").unwrap(), (2, 5));
    assert!(parse_counts("2", "fixture").is_err());
    assert!(parse_counts("2 5 extra", "fixture").is_err());
}
