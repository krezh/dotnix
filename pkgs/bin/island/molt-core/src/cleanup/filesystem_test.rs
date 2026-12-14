use std::os::unix::fs::symlink;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;
use crate::cleanup::model::CleanupKind;

static FIXTURE_ID: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn in_home() -> Self {
        Self::at(home().unwrap().join(".cache"))
    }

    fn in_temp() -> Self {
        Self::at(std::env::temp_dir())
    }

    fn at(parent: PathBuf) -> Self {
        let id = FIXTURE_ID.fetch_add(1, Ordering::Relaxed);
        let root = parent.join(format!("molt-filesystem-test-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self { root }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn group(paths: impl IntoIterator<Item = PathBuf>, bytes: u64) -> CleanupGroup {
    let items = paths
        .into_iter()
        .map(|path| CleanupItem {
            label: String::new(),
            detail: path.display().to_string(),
            bytes: Some(bytes),
            path: Some(path),
        })
        .collect::<Vec<_>>();
    CleanupGroup {
        kind: CleanupKind::Caches,
        available: true,
        reclaimable: bytes * items.len() as u64,
        items,
        note: None,
        volumes: Vec::new(),
    }
}

#[test]
fn removes_independent_paths_and_totals_their_sizes() {
    let fixture = Fixture::in_home();
    let mut paths = Vec::new();
    for index in 0..8 {
        let path = fixture.root.join(format!("cache-{index}"));
        fs::create_dir(&path).unwrap();
        fs::write(path.join("data"), [index as u8; 64]).unwrap();
        paths.push(path);
    }
    let group = group(paths, 64);

    assert_eq!(
        clean_group(
            &group,
            &|_| true,
            &AtomicBool::new(false),
            &Freed::default()
        )
        .unwrap(),
        8 * 64
    );
    assert!(group.items.iter().all(|item| {
        item.path
            .as_ref()
            .is_some_and(|path| !path.try_exists().unwrap())
    }));
}

#[test]
fn paths_not_permitted_are_refused_and_kept() {
    let fixture = Fixture::in_home();
    let kept = fixture.root.join("kept");
    fs::create_dir(&kept).unwrap();

    let error = clean_group(
        &group([kept.clone()], 1),
        &|_| false,
        &AtomicBool::new(false),
        &Freed::default(),
    )
    .unwrap_err();
    assert!(error.contains("refused"), "{error}");
    assert!(kept.exists());
}

#[test]
fn a_cleanup_root_is_never_home_or_above_it() {
    let fixture = Fixture::in_temp();
    let home = fixture.root.join("home");
    let cache = home.join(".cache");
    fs::create_dir_all(&cache).unwrap();
    symlink(&home, fixture.root.join("home-link")).unwrap();
    symlink(&fixture.root, home.join("up")).unwrap();

    assert_eq!(
        cleanup_root(&cache, &home),
        Some(fs::canonicalize(&cache).unwrap())
    );
    assert_eq!(cleanup_root(&home, &home), None);
    assert_eq!(cleanup_root(&fixture.root.join("home-link"), &home), None);
    assert_eq!(cleanup_root(&home.join("up"), &home), None);
    assert_eq!(cleanup_root(Path::new("/"), &home), None);
    assert_eq!(cleanup_root(&home.join("missing"), &home), None);
}

#[test]
fn inside_home_resolves_links_on_the_way() {
    let fixture = Fixture::in_temp();
    let home = fixture.root.join("home");
    let elsewhere = fixture.root.join("elsewhere");
    fs::create_dir_all(home.join("projects/target")).unwrap();
    fs::create_dir_all(elsewhere.join("target")).unwrap();
    symlink(&elsewhere, home.join("away")).unwrap();

    assert!(inside_home(&home.join("projects/target"), &home));
    assert!(inside_home(&home.join("away"), &home));
    assert!(!inside_home(&home.join("away/target"), &home));
    assert!(!inside_home(&home, &home));
}
