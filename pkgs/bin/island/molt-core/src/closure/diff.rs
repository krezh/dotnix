use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use crate::report::{Change, ChangeStatus};

use super::name::{compact_version, compact_versions, split_store_name};
use super::store::{StorePath, query_closures};
use super::version::compare_versions;

pub struct ClosureDiff {
    pub changes: Vec<Change>,
    pub paths: (i64, i64, i64, i64),
    pub sizes: (i64, i64),
}

pub fn query_diff(old: &Path, new: &Path) -> Result<ClosureDiff, String> {
    let (old, new) = query_closures(old, new)?;
    diff_closures(&old, &new)
}

#[derive(Default)]
struct Package<'a> {
    versions: BTreeSet<String>,
    outputs: BTreeMap<&'a str, BTreeSet<&'a str>>,
    size: i64,
}

fn packages(paths: &[StorePath]) -> BTreeMap<&str, Package<'_>> {
    let mut packages = BTreeMap::<&str, Package<'_>>::new();
    for path in paths {
        let (name, version) = split_store_name(&path.path);
        let package = packages.entry(name).or_default();
        let outputs = package.outputs.entry(version).or_default();
        if outputs.is_empty() {
            package.versions.insert(compact_version(version));
        }
        outputs.insert(path.path.as_str());
        package.size += path.nar_size;
    }
    packages
}

fn diff_closures(old: &[StorePath], new: &[StorePath]) -> Result<ClosureDiff, String> {
    let count = |count: usize| i64::try_from(count).unwrap_or(i64::MAX);
    let old_paths = old
        .iter()
        .map(|path| path.path.as_str())
        .collect::<HashSet<_>>();
    let new_paths = new
        .iter()
        .map(|path| path.path.as_str())
        .collect::<HashSet<_>>();
    let paths = (
        count(old_paths.len()),
        count(new_paths.len()),
        count(new_paths.difference(&old_paths).count()),
        count(old_paths.difference(&new_paths).count()),
    );
    let sizes = (
        old.iter().map(|path| path.nar_size).sum(),
        new.iter().map(|path| path.nar_size).sum(),
    );
    let old = packages(old);
    let mut new = packages(new);
    let mut changes = Vec::new();
    for (name, old) in old {
        if let Some(change) = package_change(name, Some(&old), new.remove(name).as_ref())? {
            changes.push(change);
        }
    }
    for (name, new) in new {
        if let Some(change) = package_change(name, None, Some(&new))? {
            changes.push(change);
        }
    }
    changes.sort_unstable_by(|left, right| left.name.cmp(&right.name));
    Ok(ClosureDiff {
        changes,
        paths,
        sizes,
    })
}

fn shortest(versions: &BTreeSet<String>) -> String {
    versions
        .iter()
        .min_by(|left, right| left.len().cmp(&right.len()).then_with(|| left.cmp(right)))
        .cloned()
        .unwrap_or_default()
}

fn package_change(
    name: &str,
    old: Option<&Package<'_>>,
    new: Option<&Package<'_>>,
) -> Result<Option<Change>, String> {
    if name.starts_with("nixos-system-") {
        return Ok(None);
    }
    let size = new.map_or(0, |package| package.size) - old.map_or(0, |package| package.size);
    let (status, old, new) = match (old, new) {
        (None, Some(new)) => (ChangeStatus::Added, String::new(), shortest(&new.versions)),
        (Some(old), None) => (
            ChangeStatus::Removed,
            shortest(&old.versions),
            String::new(),
        ),
        (Some(old), Some(new)) if old.versions != new.versions => version_change(old, new),
        (Some(old), Some(new)) => {
            let paths_changed = old.outputs != new.outputs;
            let multiplicity_only = paths_changed
                && old.outputs.keys().eq(new.outputs.keys())
                && old.outputs.iter().all(|(version, paths)| {
                    let new_paths = &new.outputs[version];
                    paths.is_subset(new_paths) || new_paths.is_subset(paths)
                });
            let rebuilt_package = paths_changed && !old.versions.contains("");
            if multiplicity_only || (!rebuilt_package && size.unsigned_abs() <= 8192) {
                return Ok(None);
            }
            (ChangeStatus::Changed, String::new(), String::new())
        }
        (None, None) => return Ok(None),
    };
    if status.is_paired() && old.is_empty() && new.is_empty() {
        return Err(format!(
            "closure diff returned {} without version data for {name}",
            status.label()
        ));
    }
    Ok(Some(Change {
        status,
        name: name.to_owned(),
        old,
        new,
        size,
    }))
}

fn version_change(old: &Package<'_>, new: &Package<'_>) -> (ChangeStatus, String, String) {
    // Retained versions supply the counterpart for one-sided version changes.
    let removed = old.versions.difference(&new.versions).next().is_some();
    let added = new.versions.difference(&old.versions).next().is_some();
    let mut direction = None;
    let mut mixed = false;
    let mut representative: Option<(&str, &str)> = None;
    for old_version in &old.versions {
        if removed && new.versions.contains(old_version) {
            continue;
        }
        for new_version in &new.versions {
            if added && old.versions.contains(new_version) {
                continue;
            }
            let ordering = compare_versions(old_version, new_version);
            if old_version.is_empty()
                || new_version.is_empty()
                || ordering.is_eq()
                || direction.is_some_and(|direction| direction != ordering)
            {
                mixed = true;
            }
            direction = Some(ordering);
            let pair = (old_version.as_str(), new_version.as_str());
            if representative.is_none_or(|(old, new)| {
                (pair.0.len() + pair.1.len(), pair.0, pair.1) < (old.len() + new.len(), old, new)
            }) {
                representative = Some(pair);
            }
        }
    }
    let status = match (mixed, direction) {
        (false, Some(Ordering::Less)) => ChangeStatus::Upgraded,
        (false, Some(Ordering::Greater)) => ChangeStatus::Downgraded,
        _ => ChangeStatus::Changed,
    };
    let (old, new) = representative
        .map(|(old, new)| compact_versions(old, new))
        .unwrap_or_default();
    (status, old, new)
}

#[cfg(test)]
#[path = "diff_test.rs"]
mod tests;
