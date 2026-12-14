use std::os::unix::fs::symlink;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

static FIXTURE_ID: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let id = FIXTURE_ID.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("molt-trash-test-{}-{id}", std::process::id()));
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

#[test]
fn a_trash_outside_home_is_listed() {
    let fixture = Fixture::new();
    let home = fixture.root.join("home");
    let trash = fixture.root.join("data/Trash");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(trash.join("files/old.txt")).unwrap();
    fs::create_dir_all(trash.join("info")).unwrap();

    let paths = candidates(&home, &trash)
        .into_iter()
        .map(|(path, _)| path)
        .collect::<Vec<_>>();
    assert_eq!(paths, [trash.join("files/old.txt")]);
}

#[test]
fn trash_folders_linked_to_home_list_nothing() {
    let fixture = Fixture::new();
    let home = fixture.root.join("home");
    let trash = home.join(".local/share/Trash");
    fs::create_dir_all(home.join("Documents")).unwrap();
    fs::create_dir_all(&trash).unwrap();
    symlink(&home, trash.join("files")).unwrap();

    assert!(candidates(&home, &trash).is_empty());
}
