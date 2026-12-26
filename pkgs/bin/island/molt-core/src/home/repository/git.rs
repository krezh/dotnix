use super::{
    command::{COMMAND_TIMEOUT, NETWORK_TIMEOUT, parse_commits, run, text},
    model::{RepositoryKind, RepositoryStatus, Revision},
};
use std::{
    path::Path,
    process::{Command, Stdio},
    sync::atomic::AtomicBool,
};

pub(super) fn check(
    root: &Path,
    refresh: bool,
    cancellation: &AtomicBool,
) -> Result<RepositoryStatus, String> {
    if refresh {
        fetch(root, cancellation)?;
    }
    status(root, cancellation)
}

pub(super) fn update(root: &Path, cancellation: &AtomicBool) -> Result<RepositoryStatus, String> {
    apply(root, cancellation)?;
    status(root, cancellation)
}

pub(super) const GIT: &str = match option_env!("MOLT_GIT") {
    Some(path) => path,
    None => "git",
};

fn fetch(root: &Path, cancellation: &AtomicBool) -> Result<(), String> {
    let mut command = git(root);
    command.args(["fetch", "--quiet"]);
    run(&mut command, "git fetch", cancellation, NETWORK_TIMEOUT).map(|_| ())
}

fn status(root: &Path, cancellation: &AtomicBool) -> Result<RepositoryStatus, String> {
    let upstream = git_text(
        root,
        [
            "rev-parse",
            "--abbrev-ref",
            "--symbolic-full-name",
            "@{upstream}",
        ],
        "git upstream lookup",
        cancellation,
    )?;
    let counts = git_text(
        root,
        ["rev-list", "--left-right", "--count", "HEAD...@{upstream}"],
        "git revision comparison",
        cancellation,
    )?;
    let (local, incoming) = parse_counts(&counts, "git revision comparison")?;
    let log = git_text(
        root,
        [
            "log",
            "--format=%h%x1f%an%x1f%ct%x1f%s",
            "HEAD..@{upstream}",
        ],
        "git incoming log",
        cancellation,
    )?;
    Ok(RepositoryStatus {
        kind: RepositoryKind::Git,
        upstream,
        incoming,
        local,
        commits: parse_commits(&log, "git incoming log")?,
    })
}

/// Untracked files do not count as changes, as nix leaves them out.
pub(super) fn revision(root: &Path, cancellation: &AtomicBool) -> Result<Revision, String> {
    let id = git_text(
        root,
        ["rev-parse", "--short=12", "HEAD"],
        "git revision lookup",
        cancellation,
    )?;
    let changes = git_text(
        root,
        [
            "--no-optional-locks",
            "status",
            "--porcelain",
            "--untracked-files=no",
        ],
        "git working tree check",
        cancellation,
    )?;
    Ok(Revision {
        id,
        changed: !changes.is_empty(),
    })
}

fn apply(root: &Path, cancellation: &AtomicBool) -> Result<(), String> {
    let changes = git_text(
        root,
        ["status", "--porcelain"],
        "git working tree check",
        cancellation,
    )?;
    if !changes.is_empty() {
        return Err(
            "Git working tree has local changes; commit or stash them before updating".to_owned(),
        );
    }
    fetch(root, cancellation)?;
    let mut command = git(root);
    command.args(["merge", "--ff-only", "@{upstream}"]);
    run(
        &mut command,
        "git fast-forward",
        cancellation,
        COMMAND_TIMEOUT,
    )
    .map(|_| ())
}

fn git_text<const N: usize>(
    root: &Path,
    arguments: [&str; N],
    name: &str,
    cancellation: &AtomicBool,
) -> Result<String, String> {
    let mut command = git(root);
    command.args(arguments);
    let output = run(&mut command, name, cancellation, COMMAND_TIMEOUT)?;
    text(&output.stdout, name)
}

fn git(root: &Path) -> Command {
    let mut command = Command::new(GIT);
    command
        .args(["-c", "color.ui=false", "-C"])
        .arg(root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null());
    command
}

pub(super) fn parse_counts(value: &str, name: &str) -> Result<(usize, usize), String> {
    let mut values = value.split_whitespace();
    let left = values
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| format!("{name} returned invalid revision counts"))?;
    let right = values
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| format!("{name} returned invalid revision counts"))?;
    if values.next().is_some() {
        return Err(format!("{name} returned invalid revision counts"));
    }
    Ok((left, right))
}
