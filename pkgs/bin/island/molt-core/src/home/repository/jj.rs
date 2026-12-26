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
        fetch(root, cancellation, true)?;
    }
    status(root, cancellation, true)
}

pub(super) fn update(root: &Path, cancellation: &AtomicBool) -> Result<RepositoryStatus, String> {
    apply(root, cancellation)?;
    status(root, cancellation, false)
}

pub(super) const JJ: &str = match option_env!("MOLT_JJ") {
    Some(path) => path,
    None => "jj",
};

fn fetch(root: &Path, cancellation: &AtomicBool, ignore_working_copy: bool) -> Result<(), String> {
    let mut command = jj(root);
    if ignore_working_copy {
        command.arg("--ignore-working-copy");
    }
    command.args([
        "--config",
        "git.abandon-unreachable-commits=false",
        "git",
        "fetch",
    ]);
    run(&mut command, "jj git fetch", cancellation, NETWORK_TIMEOUT).map(|_| ())
}

fn status(
    root: &Path,
    cancellation: &AtomicBool,
    ignore_working_copy: bool,
) -> Result<RepositoryStatus, String> {
    let incoming = jj_revision_count(root, "@..trunk()", cancellation, ignore_working_copy)?;
    let local = jj_revision_count(
        root,
        "(trunk()..@) ~ (@ & empty())",
        cancellation,
        ignore_working_copy,
    )?;
    let mut command = jj(root);
    if ignore_working_copy {
        command.arg("--ignore-working-copy");
    }
    command.args([
        "log",
        "--no-graph",
        "--revisions",
        "@..trunk()",
        "--template",
        r#"commit_id.short(12) ++ "\x1f" ++ author.name() ++ "\x1f" ++ committer.timestamp().format("%s") ++ "\x1f" ++ description.first_line() ++ "\n""#,
    ]);
    let output = run(
        &mut command,
        "jj incoming log",
        cancellation,
        COMMAND_TIMEOUT,
    )?;
    Ok(RepositoryStatus {
        kind: RepositoryKind::Jj,
        upstream: "trunk".to_owned(),
        incoming,
        local,
        commits: parse_commits(&text(&output.stdout, "jj incoming log")?, "jj incoming log")?,
    })
}

pub(super) fn revision(root: &Path, cancellation: &AtomicBool) -> Result<Revision, String> {
    let mut command = jj(root);
    command.args([
        "log",
        "--no-graph",
        "--revisions",
        "@",
        "--template",
        r#"parents.map(|parent| parent.commit_id().short(12)).join(" ") ++ "\n" ++ if(empty, "", "changed")"#,
    ]);
    let output = run(
        &mut command,
        "jj revision lookup",
        cancellation,
        COMMAND_TIMEOUT,
    )?;
    let output = text(&output.stdout, "jj revision lookup")?;
    let mut lines = output.lines();
    let id = lines
        .next()
        .and_then(|parents| parents.split_whitespace().next())
        .ok_or("jj revision lookup returned no commit")?;
    Ok(Revision {
        id: id.to_owned(),
        changed: lines.next().is_some(),
    })
}

fn apply(root: &Path, cancellation: &AtomicBool) -> Result<(), String> {
    if jj_has_conflicts(root, None, cancellation)? {
        return Err(
            "jj working branch already contains conflicts; resolve them before updating".to_owned(),
        );
    }
    fetch(root, cancellation, false)?;
    let mut rebase = jj(root);
    rebase.args([
        "--no-integrate-operation",
        "rebase",
        "--branch",
        "@",
        "--onto",
        "trunk()",
    ]);
    let output = run(
        &mut rebase,
        "jj rebase preview",
        cancellation,
        COMMAND_TIMEOUT,
    )?;
    let said = String::from_utf8_lossy(&output.stderr);
    if said.lines().any(|line| line.trim() == "Nothing changed.") {
        return Ok(());
    }
    let operation = std::str::from_utf8(&output.stderr)
        .ok()
        .and_then(|stderr| {
            stderr.lines().find_map(|line| {
                line.strip_prefix(
                    "Operation left uncommitted because --no-integrate-operation was requested: ",
                )
            })
        })
        .filter(|value| {
            value.len() >= 12 && value.chars().all(|character| character.is_ascii_hexdigit())
        })
        .ok_or("jj rebase preview returned an invalid operation ID")?;
    if jj_has_conflicts(root, Some(operation), cancellation)? {
        return Err(
            "Updating would introduce jj conflicts; the repository was left unchanged".to_owned(),
        );
    }
    let mut integrate = jj(root);
    integrate.args(["operation", "integrate", operation]);
    run(
        &mut integrate,
        "jj operation integration",
        cancellation,
        COMMAND_TIMEOUT,
    )?;
    let mut workspace = jj(root);
    workspace.args(["workspace", "update-stale"]);
    run(
        &mut workspace,
        "jj workspace update",
        cancellation,
        COMMAND_TIMEOUT,
    )?;
    Ok(())
}

fn jj_has_conflicts(
    root: &Path,
    operation: Option<&str>,
    cancellation: &AtomicBool,
) -> Result<bool, String> {
    let mut command = jj(root);
    if let Some(operation) = operation {
        command.args(["--at-operation", operation]);
    }
    command.args([
        "log",
        "--no-graph",
        "--revisions",
        "conflicts() & ((trunk()..@)::)",
        "--template",
        "commit_id ++ \"\\n\"",
    ]);
    let output = run(
        &mut command,
        "jj conflict check",
        cancellation,
        COMMAND_TIMEOUT,
    )?;
    Ok(!text(&output.stdout, "jj conflict check")?.is_empty())
}

fn jj_revision_count(
    root: &Path,
    revset: &str,
    cancellation: &AtomicBool,
    ignore_working_copy: bool,
) -> Result<usize, String> {
    let mut command = jj(root);
    if ignore_working_copy {
        command.arg("--ignore-working-copy");
    }
    command.args(["log", "--revisions", revset, "--count"]);
    let output = run(
        &mut command,
        "jj revision count",
        cancellation,
        COMMAND_TIMEOUT,
    )?;
    text(&output.stdout, "jj revision count")?
        .parse()
        .map_err(|_| "jj revision count returned an invalid number".to_owned())
}

fn jj(root: &Path) -> Command {
    let mut command = Command::new(JJ);
    command
        .args(["--no-pager", "--color", "never", "--repository"])
        .arg(root)
        .stdin(Stdio::null());
    command
}
