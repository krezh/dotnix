use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

use super::github;
use crate::command::{self, OutputLimits};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockUpdate {
    path: PathBuf,
    before: Option<Vec<u8>>,
    after: Vec<u8>,
}

impl LockUpdate {
    pub fn changed(&self) -> bool {
        self.before.as_deref() != Some(self.after.as_slice())
    }

    /// This update followed by `next`, so undoing restores the lock from before this one. When
    /// flake.lock changed outside Molt in between, `next` starts over, so undo keeps those edits.
    pub fn followed_by(self, next: LockUpdate) -> LockUpdate {
        if self.path != next.path || next.before.as_deref() != Some(self.after.as_slice()) {
            return next;
        }
        LockUpdate {
            path: self.path,
            before: self.before,
            after: next.after,
        }
    }
}

pub(super) const NIX: &str = "nix";
const GIT: &str = match option_env!("MOLT_GIT") {
    Some(path) => path,
    None => "git",
};
const UPDATE_TIMEOUT: Duration = Duration::from_secs(20 * 60);
const HISTORY_TIMEOUT: Duration = Duration::from_secs(2 * 60);
const MAX_OUTPUT: usize = 4 * 1024 * 1024;
pub(super) const HISTORY_LIMIT: usize = 48;
static HISTORY_ID: AtomicU64 = AtomicU64::new(0);
static LOCK_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlakeInput {
    pub name: String,
    pub source: String,
    pub source_kind: String,
    pub revision: String,
    pub last_modified: Option<i64>,
    pub follows: Option<String>,
    pub flake_ref: Option<String>,
    pub remote_url: Option<String>,
    pub remote_ref: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevisionRecord {
    pub revision: String,
    pub flake_ref: String,
    pub date: String,
    pub summary: String,
}

#[derive(Debug, Deserialize)]
struct LockFile {
    nodes: HashMap<String, LockNode>,
    root: String,
}

#[derive(Debug, Deserialize)]
struct LockNode {
    #[serde(default)]
    inputs: HashMap<String, Value>,
    #[serde(default)]
    locked: Option<Value>,
    #[serde(default)]
    original: Option<Value>,
}

pub fn load(directory: &Path) -> Result<(String, Vec<FlakeInput>), String> {
    let path = lock_path(directory);
    let content = fs::read_to_string(&path)
        .map_err(|error| format!("failed to read {}: {error}", path.display()))?;
    let inputs = parse_inputs(&content, &path)?;
    Ok((content, inputs))
}

pub fn history(
    directory: &Path,
    input_name: &str,
    cancellation: &AtomicBool,
) -> Result<Vec<RevisionRecord>, String> {
    let (_, inputs) = load(directory)?;
    let input = inputs
        .into_iter()
        .find(|input| input.name == input_name)
        .ok_or_else(|| format!("input {input_name:?} is no longer in flake.lock"))?;
    if input.source_kind == "github"
        && let Some(records) = github::branch_history(&input, cancellation)?
    {
        return Ok(records);
    }
    let remote_url = input
        .remote_url
        .as_deref()
        .ok_or_else(|| format!("{} does not expose a Git remote", input.name))?;
    let target = input.remote_ref.as_deref().unwrap_or("HEAD");
    let repository = TemporaryRepository::new()?;

    let mut init = Command::new(GIT);
    init.args(["init", "--bare", "--quiet"])
        .arg(&repository.path);
    run_output(
        &mut init,
        "remote revision workspace",
        cancellation,
        HISTORY_TIMEOUT,
    )?;

    let mut fetch = Command::new(GIT);
    fetch.current_dir(&repository.path).args([
        "fetch",
        "--quiet",
        "--depth",
        &HISTORY_LIMIT.to_string(),
        // Commits only: the log reads hash, date, and subject, never trees or blobs.
        "--filter=tree:0",
        "--no-tags",
        "--",
        remote_url,
        target,
    ]);
    run_output(
        &mut fetch,
        "remote flake revision fetch",
        cancellation,
        HISTORY_TIMEOUT,
    )?;

    let mut log = Command::new(GIT);
    log.current_dir(&repository.path).args([
        "log",
        "--format=%H%x1f%cI%x1f%s",
        "--max-count",
        &HISTORY_LIMIT.to_string(),
        "FETCH_HEAD",
    ]);
    let output = run_output(
        &mut log,
        "remote flake revision history",
        cancellation,
        HISTORY_TIMEOUT,
    )?;
    let text = String::from_utf8(output.stdout)
        .map_err(|_| "remote revision history returned invalid UTF-8".to_owned())?;
    parse_remote_history(&text, &input)
}

/// `progress` receives what Nix has fetched so far, throttled to a few updates a second.
pub fn update(
    directory: &Path,
    input: Option<&str>,
    cancellation: &AtomicBool,
    progress: impl Fn(LockProgress),
) -> Result<LockUpdate, String> {
    let lock = lock_path(directory);
    let temporary = temporary_lock_path(&lock);
    let before = read_lock(&lock)?;
    let mut command = Command::new(NIX);
    command.current_dir(directory).args(["flake", "update"]);
    if let Some(input) = input {
        command.arg(input);
    }
    command.arg("--output-lock-file").arg(&temporary);
    let label = input.map_or("flake inputs update", |_| "flake input update");
    if let Err(error) = run_lock_command(&mut command, label, cancellation, progress) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    commit_lock_update(lock, temporary, before)
}

/// `progress` receives what Nix has fetched so far, throttled to a few updates a second.
pub fn update_at_revision(
    directory: &Path,
    input: &str,
    flake_ref: &str,
    cancellation: &AtomicBool,
    progress: impl Fn(LockProgress),
) -> Result<LockUpdate, String> {
    let lock = lock_path(directory);
    let temporary = temporary_lock_path(&lock);
    let before = read_lock(&lock)?;
    let mut command = Command::new(NIX);
    command
        .current_dir(directory)
        .args(["flake", "update", input, "--flake"])
        .arg(directory)
        .args(["--override-input", input, flake_ref, "--output-lock-file"])
        .arg(&temporary);
    if let Err(error) = run_lock_command(
        &mut command,
        "flake input revision change",
        cancellation,
        progress,
    ) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    commit_lock_update(lock, temporary, before)
}

pub fn restore(update: &LockUpdate) -> Result<(), String> {
    let current = fs::read(&update.path).map_err(|error| {
        format!(
            "failed to read {} before undo: {error}",
            update.path.display()
        )
    })?;
    if current != update.after {
        return Err(format!(
            "{} changed after the Molt update; refusing to overwrite it",
            update.path.display()
        ));
    }
    match &update.before {
        Some(content) => {
            let temporary = temporary_lock_path(&update.path);
            fs::write(&temporary, content)
                .map_err(|error| format!("failed to write {}: {error}", temporary.display()))?;
            fs::rename(&temporary, &update.path).map_err(|error| {
                let _ = fs::remove_file(&temporary);
                format!("failed to restore {}: {error}", update.path.display())
            })
        }
        None => fs::remove_file(&update.path)
            .map_err(|error| format!("failed to remove {}: {error}", update.path.display())),
    }
}

fn read_lock(lock: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(lock) {
        Ok(content) => Ok(Some(content)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("failed to read {}: {error}", lock.display())),
    }
}

/// `before` is the lock content read before Nix started, so edits made meanwhile are not lost.
fn commit_lock_update(
    lock: PathBuf,
    temporary: PathBuf,
    before: Option<Vec<u8>>,
) -> Result<LockUpdate, String> {
    let result = (|| {
        let after = fs::read(&temporary)
            .map_err(|error| format!("failed to read {}: {error}", temporary.display()))?;
        if read_lock(&lock)? != before {
            return Err(format!(
                "{} changed during the Molt update; refusing to overwrite it",
                lock.display()
            ));
        }
        fs::rename(&temporary, &lock)
            .map_err(|error| format!("failed to replace {}: {error}", lock.display()))?;
        Ok(after)
    })();
    let after = result.inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })?;
    Ok(LockUpdate {
        path: lock,
        before,
        after,
    })
}

fn temporary_lock_path(lock: &Path) -> PathBuf {
    let id = LOCK_ID.fetch_add(1, Ordering::Relaxed);
    lock.with_extension(format!("lock.molt-{}-{id}", std::process::id()))
}

fn lock_path(directory: &Path) -> PathBuf {
    directory.join("flake.lock")
}

fn parse_inputs(content: &str, path: &Path) -> Result<Vec<FlakeInput>, String> {
    let lock: LockFile = serde_json::from_str(content)
        .map_err(|error| format!("invalid {}: {error}", path.display()))?;
    let root = lock
        .nodes
        .get(&lock.root)
        .ok_or_else(|| format!("{} has no root node", path.display()))?;
    let mut inputs = root
        .inputs
        .iter()
        .map(|(name, reference)| input_from_reference(name, reference, &lock))
        .collect::<Result<Vec<_>, _>>()?;
    inputs.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(inputs)
}

pub fn revision_ref(input: &FlakeInput, revision: &str) -> Result<String, String> {
    let revision = revision.trim();
    if revision.is_empty() || revision.chars().any(char::is_whitespace) {
        return Err("Enter a commit, tag, or branch without whitespace".to_owned());
    }
    let current = input
        .flake_ref
        .as_ref()
        .ok_or_else(|| format!("{} does not support revision selection", input.name))?;
    let (address, query) = current.split_once('?').unwrap_or((current, ""));
    if let Some(prefix) = address.strip_suffix(&format!("/{}", input.revision)) {
        let query = if query.is_empty() {
            String::new()
        } else {
            format!("?{query}")
        };
        return Ok(format!("{prefix}/{revision}{query}"));
    }
    let mut parameters: Vec<String> = query.split('&').map(str::to_owned).collect();
    if !parameters.iter().any(|each| each.starts_with("rev=")) {
        return Err(format!(
            "{} does not support revision selection",
            input.name
        ));
    }
    let commit = is_commit(revision);
    parameters.retain(|each| !each.starts_with("rev=") && (commit || !each.starts_with("ref=")));
    parameters.push(format!(
        "{}={}",
        if commit { "rev" } else { "ref" },
        github::encode_query(revision)
    ));
    Ok(format!("{address}?{}", parameters.join("&")))
}

fn is_commit(revision: &str) -> bool {
    matches!(revision.len(), 40 | 64) && revision.chars().all(|char| char.is_ascii_hexdigit())
}

struct TemporaryRepository {
    path: PathBuf,
}

impl TemporaryRepository {
    fn new() -> Result<Self, String> {
        let id = HISTORY_ID.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("molt-remote-history-{}-{id}", std::process::id()));
        if path.exists() {
            fs::remove_dir_all(&path)
                .map_err(|error| format!("failed to reset {}: {error}", path.display()))?;
        }
        Ok(Self { path })
    }
}

impl Drop for TemporaryRepository {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn parse_remote_history(text: &str, input: &FlakeInput) -> Result<Vec<RevisionRecord>, String> {
    text.lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let mut fields = line.splitn(3, '\x1f');
            let revision = fields
                .next()
                .filter(|field| !field.is_empty())
                .ok_or_else(|| "remote history omitted a commit revision".to_owned())?;
            let date = fields
                .next()
                .ok_or_else(|| "remote history omitted a commit date".to_owned())?;
            let summary = fields.next().unwrap_or("Remote commit");
            Ok(RevisionRecord {
                revision: revision.to_owned(),
                flake_ref: revision_ref(input, revision)?,
                date: date.to_owned(),
                summary: summary.to_owned(),
            })
        })
        .collect()
}

/// Fetch state while Nix rewrites the lock file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LockProgress {
    pub downloaded: u64,
    /// Whether a download is still running. Once it ends, Nix is unpacking the source into the
    /// store (and, with `auto-optimise-store`, hardlinking every file), which logs nothing.
    pub downloading: bool,
}

/// Runs a lock-rewriting Nix command with internal-json logging, reporting fetch progress.
/// Changing a revision fetches the input's full source (the lock records its narHash), which for
/// nixpkgs is a ~50 MB tarball, so this is where the time goes.
fn run_lock_command(
    command: &mut Command,
    label: &str,
    cancellation: &AtomicBool,
    progress: impl Fn(LockProgress),
) -> Result<(), String> {
    command.args(["--log-format", "internal-json", "-v"]);
    crate::nix::run_nix_command(command, label, cancellation, UPDATE_TIMEOUT, |snapshot| {
        progress(LockProgress {
            downloaded: snapshot.downloads.done,
            downloading: snapshot.active_transfers > 0,
        });
    })
    .map(|_| ())
}

fn run_output(
    command: &mut Command,
    label: &str,
    cancellation: &AtomicBool,
    timeout: Duration,
) -> Result<std::process::Output, String> {
    command::run(
        command,
        label,
        cancellation,
        timeout,
        OutputLimits {
            stdout: MAX_OUTPUT,
            stderr: MAX_OUTPUT,
        },
        |_| {},
        |stderr| {
            let detail = String::from_utf8_lossy(stderr).trim().to_owned();
            if detail.is_empty() {
                format!("{label} failed")
            } else {
                detail
            }
        },
    )
}

fn input_from_reference(
    name: &str,
    reference: &Value,
    lock: &LockFile,
) -> Result<FlakeInput, String> {
    let follows = reference.as_array().map(|path| {
        path.iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("/")
    });
    let node = resolve_reference(reference, lock, &mut HashSet::new())
        .and_then(|node_name| lock.nodes.get(&node_name))
        .ok_or_else(|| format!("input {name:?} points to a missing lock node"))?;
    let original = node.original.as_ref();
    let locked = node.locked.as_ref().or(original);
    Ok(FlakeInput {
        name: name.to_owned(),
        source: locked.map_or_else(|| "indirect input".to_owned(), source_label),
        source_kind: locked
            .and_then(|value| value.get("type"))
            .and_then(Value::as_str)
            .unwrap_or("indirect")
            .to_owned(),
        revision: locked
            .and_then(revision_label)
            .unwrap_or_else(|| "unlocked".to_owned()),
        last_modified: locked
            .and_then(|value| value.get("lastModified"))
            .and_then(Value::as_i64),
        follows,
        flake_ref: locked.and_then(|locked| flake_reference(locked, original)),
        remote_url: locked.and_then(remote_url),
        remote_ref: original
            .and_then(remote_ref)
            .or_else(|| locked.and_then(remote_ref)),
    })
}

/// Returns the name of the lock node `reference` points to; follows paths start at the root.
fn resolve_reference(
    reference: &Value,
    lock: &LockFile,
    visited: &mut HashSet<String>,
) -> Option<String> {
    if let Some(node_name) = reference.as_str() {
        return Some(node_name.to_owned());
    }
    let path = reference.as_array()?;
    let mut node_name = lock.root.clone();
    for segment in path {
        let segment = segment.as_str()?;
        if !visited.insert(format!("{node_name}/{segment}")) {
            return None;
        }
        let next = lock.nodes.get(&node_name)?.inputs.get(segment)?;
        node_name = resolve_reference(next, lock, visited)?;
    }
    Some(node_name)
}

fn source_label(value: &Value) -> String {
    let owner = value.get("owner").and_then(Value::as_str);
    let repo = value.get("repo").and_then(Value::as_str);
    if let (Some(owner), Some(repo)) = (owner, repo) {
        return format!("{owner}/{repo}");
    }
    if let Some(url) = value.get("url").and_then(Value::as_str) {
        return url.to_owned();
    }
    if let Some(path) = value.get("path").and_then(Value::as_str) {
        return path.to_owned();
    }
    value
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("unknown source")
        .to_owned()
}

fn revision_label(value: &Value) -> Option<String> {
    ["rev", "ref", "narHash"]
        .into_iter()
        .find_map(|key| value.get(key).and_then(Value::as_str).map(str::to_owned))
}

fn flake_reference(value: &Value, original: Option<&Value>) -> Option<String> {
    let kind = value.get("type")?.as_str()?;
    let revision = revision_label(value)?;
    let (address, kept): (String, &[&str]) = match kind {
        "github" | "gitlab" | "sourcehut" => {
            let owner = value.get("owner")?.as_str()?;
            let repo = value.get("repo")?.as_str()?;
            (
                format!("{kind}:{owner}/{repo}/{revision}"),
                &["dir", "host"],
            )
        }
        "git" => {
            let url = value.get("url")?.as_str()?;
            let address = if url.starts_with("git+") {
                url.to_owned()
            } else {
                format!("git+{url}")
            };
            (address, &["dir", "submodules", "allRefs", "shallow", "lfs"])
        }
        _ => return None,
    };
    let mut parameters: Vec<String> = kept
        .iter()
        .filter_map(|name| {
            let value = match value.get(*name)? {
                Value::Bool(true) => "1".to_owned(),
                Value::String(text) => github::encode_query(text),
                _ => return None,
            };
            Some(format!("{name}={value}"))
        })
        .collect();
    if kind == "git" {
        if let Some(branch) = original.and_then(remote_ref).or_else(|| remote_ref(value)) {
            parameters.push(format!("ref={}", github::encode_query(&branch)));
        }
        parameters.push(format!("rev={revision}"));
    }
    if parameters.is_empty() {
        return Some(address);
    }
    let separator = if address.contains('?') { '&' } else { '?' };
    Some(format!("{address}{separator}{}", parameters.join("&")))
}

fn remote_url(value: &Value) -> Option<String> {
    match value.get("type")?.as_str()? {
        "github" => Some(format!(
            "https://github.com/{}/{}.git",
            value.get("owner")?.as_str()?,
            value.get("repo")?.as_str()?
        )),
        "gitlab" => Some(format!(
            "https://gitlab.com/{}/{}.git",
            value.get("owner")?.as_str()?,
            value.get("repo")?.as_str()?
        )),
        "sourcehut" => Some(format!(
            "https://git.sr.ht/{}/{}",
            value.get("owner")?.as_str()?,
            value.get("repo")?.as_str()?
        )),
        "git" => value
            .get("url")?
            .as_str()
            .map(|url| url.strip_prefix("git+").unwrap_or(url).to_owned()),
        _ => None,
    }
}

fn remote_ref(value: &Value) -> Option<String> {
    value.get("ref")?.as_str().map(str::to_owned)
}
#[cfg(test)]
#[path = "lock_test.rs"]
mod tests;
