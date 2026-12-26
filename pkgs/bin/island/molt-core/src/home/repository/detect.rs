use super::{
    git, jj,
    model::{RepositoryKind, RepositoryStatus, Revision},
};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Clone, Debug)]
struct Repository {
    kind: RepositoryKind,
    root: PathBuf,
}

/// Compares the working copy with its upstream, fetching first unless `fetch` is false.
pub fn check(
    directory: &Path,
    fetch: bool,
    cancellation: &AtomicBool,
) -> Result<RepositoryStatus, String> {
    let repository = detect(directory)?;
    match repository.kind {
        RepositoryKind::Git => git::check(&repository.root, fetch, cancellation),
        RepositoryKind::Jj => jj::check(&repository.root, fetch, cancellation),
    }
}

pub fn update(directory: &Path, cancellation: &AtomicBool) -> Result<RepositoryStatus, String> {
    let repository = detect(directory)?;
    match repository.kind {
        RepositoryKind::Git => git::update(&repository.root, cancellation),
        RepositoryKind::Jj => jj::update(&repository.root, cancellation),
    }
}

/// The commit the working copy is on. A jj repository with a `.git` beside it is read through Git,
/// as nix does, which leaves jj's working copy commit alone.
pub fn revision(directory: &Path, cancellation: &AtomicBool) -> Result<Revision, String> {
    let repository = detect(directory)?;
    if repository.root.join(".git").exists() {
        git::revision(&repository.root, cancellation)
    } else {
        jj::revision(&repository.root, cancellation)
    }
}

fn detect(directory: &Path) -> Result<Repository, String> {
    let directory = directory
        .canonicalize()
        .map_err(|error| format!("could not resolve {}: {error}", directory.display()))?;
    for ancestor in directory.ancestors() {
        if ancestor.join(".jj").is_dir() {
            return Ok(Repository {
                kind: RepositoryKind::Jj,
                root: ancestor.to_owned(),
            });
        }
        if ancestor.join(".git").exists() {
            return Ok(Repository {
                kind: RepositoryKind::Git,
                root: ancestor.to_owned(),
            });
        }
    }
    Err(format!(
        "{} is not inside a Git or jj repository",
        directory.display()
    ))
}

#[cfg(test)]
#[path = "detect_test.rs"]
mod tests;
