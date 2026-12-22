use std::{
    fs::{self, File, TryLockError},
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use super::{held_at, hold_at, map_held, map_hold};

static NEXT: AtomicU64 = AtomicU64::new(0);

fn temp_path(tag: &str) -> PathBuf {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "island-only-test-{}-{id}-{tag}",
        std::process::id()
    ))
}

fn dummy_file(path: &Path) -> File {
    File::create(path).expect("create temp file")
}

#[test]
fn hold_maps_only_would_block_as_contention() {
    let path = temp_path("map-hold");
    let acquired = map_hold(dummy_file(&path), &path, Ok(())).expect("ok");
    assert!(acquired.is_some());

    let contended = map_hold(dummy_file(&path), &path, Err(TryLockError::WouldBlock)).expect("ok");
    assert!(contended.is_none());

    for errno in [libc::ENOLCK, libc::EINTR, libc::EIO, libc::EOPNOTSUPP] {
        let error = TryLockError::Error(io::Error::from_raw_os_error(errno));
        assert!(map_hold(dummy_file(&path), &path, Err(error)).is_err());
    }

    let _ = fs::remove_file(&path);
}

#[test]
fn held_treats_only_would_block_as_active() {
    let path = temp_path("map-held");
    assert!(map_held(dummy_file(&path), Ok(())).is_none());
    assert!(map_held(dummy_file(&path), Err(TryLockError::WouldBlock)).is_some());

    for errno in [libc::ENOLCK, libc::EINTR, libc::EIO, libc::EOPNOTSUPP] {
        let error = TryLockError::Error(io::Error::from_raw_os_error(errno));
        assert!(map_held(dummy_file(&path), Err(error)).is_none());
    }

    let _ = fs::remove_file(&path);
}

#[test]
fn flock_contention_and_release() {
    let path = temp_path("flock");
    let first = hold_at(&path).expect("hold first").expect("acquired");
    assert!(hold_at(&path).expect("hold second").is_none());
    assert!(held_at(&path).is_some());
    drop(first);
    assert!(held_at(&path).is_none());
    assert!(hold_at(&path).expect("hold after drop").is_some());
    let _ = fs::remove_file(&path);
}
