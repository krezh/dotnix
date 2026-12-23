use std::sync::atomic::AtomicU64;

use super::*;

static FIXTURE_ID: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let id = FIXTURE_ID.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("molt-caches-test-{}-{id}", std::process::id()));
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

fn listed(home: &Path, cache_home: &Path) -> Vec<PathBuf> {
    let mut paths = candidates(
        home,
        cache_home,
        &["kept".to_owned()],
        &AtomicBool::new(false),
    )
    .into_iter()
    .map(|(path, _)| path)
    .collect::<Vec<_>>();
    paths.sort();
    paths
}

#[test]
fn the_cache_directory_lists_its_entries() {
    let fixture = Fixture::new();
    let home = fixture.root.join("home");
    fs::create_dir_all(home.join(".cache/app")).unwrap();
    fs::create_dir_all(home.join(".cache/kept")).unwrap();

    let listed = listed(&home, &home.join(".cache"));
    assert!(listed.contains(&home.join(".cache/app")));
    assert!(!listed.contains(&home.join(".cache/kept")));
}

#[test]
fn a_cache_directory_at_or_above_home_lists_nothing_from_it() {
    let fixture = Fixture::new();
    let home = fixture.root.join("home");
    fs::create_dir_all(home.join("Documents")).unwrap();

    for cache_home in [home.clone(), fixture.root.clone()] {
        let paths = listed(&home, &cache_home);
        assert!(!paths.contains(&home.join("Documents")), "{paths:?}");
        assert!(!paths.contains(&home), "{paths:?}");
    }
}
