use std::{
    fs::{self, File},
    os::unix::fs::PermissionsExt,
    path::Path,
    sync::mpsc,
    time::{Duration, SystemTime},
};

use notify::{
    Event, EventKind,
    event::{AccessKind, CreateKind, ModifyKind, RemoveKind},
};

use super::{Changed, Keeper, changed, copy_changed, copy_papers, keep_face, notes};
use crate::lock::wallpaper;

#[test]
fn keeps_the_face_up_to_date_and_drops_it_once_gone() {
    let root = std::env::temp_dir().join(format!("island-keep-face-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let (home_face, kept_face) = (root.join(".face"), root.join("face"));

    keep_face(&home_face, &kept_face);
    assert!(!kept_face.exists());

    fs::write(&home_face, b"me").unwrap();
    keep_face(&home_face, &kept_face);
    assert_eq!(fs::read(&kept_face).unwrap(), b"me");

    fs::write(&home_face, b"me, later").unwrap();
    keep_face(&home_face, &kept_face);
    assert_eq!(fs::read(&kept_face).unwrap(), b"me, later");

    fs::remove_file(&home_face).unwrap();
    keep_face(&home_face, &kept_face);
    assert!(!kept_face.exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn tells_the_face_from_the_wallpapers() {
    let (cache, home) = (Path::new("/cache/awww"), Path::new("/home/me"));
    let home_face = home.join(".face");
    let event = |kind, path: &Path| Event::new(kind).add_path(path.to_owned());
    let heard = |event: &Event| changed(event, Some(cache), Some(&home_face));

    let created = EventKind::Create(CreateKind::File);
    let removed = EventKind::Remove(RemoveKind::File);
    let read = EventKind::Access(AccessKind::Any);
    assert_eq!(heard(&event(created, &home_face)), Some(Changed::Face));
    assert_eq!(heard(&event(removed, &home_face)), Some(Changed::Face));
    assert_eq!(heard(&event(read, &home_face)), None);
    assert_eq!(heard(&event(created, &home.join("notes.txt"))), None);
    let note = cache.join("v0.12").join("DP-1");
    let written = EventKind::Modify(ModifyKind::Any);
    assert_eq!(heard(&event(written, &note)), Some(Changed::Papers));
    assert_eq!(heard(&event(removed, &note)), None);
    let made = EventKind::Create(CreateKind::Folder);
    assert_eq!(heard(&event(made, cache)), Some(Changed::Papers));
    assert_eq!(heard(&event(made, Path::new("/cache/other"))), None);
    assert_eq!(
        changed(&event(created, &home_face), Some(cache), None),
        None
    );
}

#[test]
fn copies_what_awww_shows_and_names_the_copy() {
    let root = std::env::temp_dir().join(format!("island-keep-{}", std::process::id()));
    let (cache, kept) = (root.join("awww"), root.join("kept"));
    fs::create_dir_all(cache.join("v0.12")).unwrap();
    fs::create_dir_all(&kept).unwrap();
    let picture = root.join("sunset.jpg");
    fs::write(&picture, b"not really a picture").unwrap();
    let note = format!("\0crop:top\0Lanczos3\0{}", picture.display());
    fs::write(cache.join("v0.12").join("DP-1"), note).unwrap();
    for folder in [kept.join("papers"), notes(&kept).join("island")] {
        fs::create_dir_all(&folder).unwrap();
    }
    for folder in [
        kept.join("papers"),
        notes(&kept),
        notes(&kept).join("island"),
    ] {
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
    }

    copy_papers(&cache, &kept);

    let copy = kept.join("papers").join("DP-1.jpg");
    assert_eq!(fs::read(&copy).unwrap(), b"not really a picture");
    let read = wallpaper::notes(&notes(&kept));
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].0, "DP-1");
    assert_eq!(read[0].2, copy);
    for folder in [
        kept.join("papers"),
        notes(&kept),
        notes(&kept).join("island"),
    ] {
        let mode = fs::metadata(&folder).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755, "{}", folder.display());
    }
    assert_eq!(
        fs::metadata(&copy).unwrap().permissions().mode() & 0o777,
        0o644
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_picture_of_the_same_size_replaced_is_copied_again() {
    let root = std::env::temp_dir().join(format!("island-keep-same-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let (from, to) = (root.join("from.png"), root.join("to.png"));
    fs::write(&from, b"first").unwrap();
    copy_changed(&from, &to).unwrap();
    fs::write(&from, b"other").unwrap();
    let older = SystemTime::now() - Duration::from_secs(3600);
    File::options()
        .write(true)
        .open(&from)
        .unwrap()
        .set_modified(older)
        .unwrap();

    copy_changed(&from, &to).unwrap();

    assert_eq!(fs::read(&to).unwrap(), b"other");
    fs::remove_dir_all(root).unwrap();
}

/// Writes awww's note for `output` in `version`, naming a picture holding `bytes`.
fn note(root: &Path, cache: &Path, version: &str, output: &str, bytes: &[u8]) {
    let picture = root.join(format!("{output}-{version}.jpg"));
    fs::write(&picture, bytes).unwrap();
    fs::create_dir_all(cache.join(version)).unwrap();
    let note = format!("\0crop:top\0Lanczos3\0{}", picture.display());
    fs::write(cache.join(version).join(output), note).unwrap();
}

/// Lets go of what was heard so far.
fn drain(heard: &mpsc::Receiver<Changed>) {
    while heard.recv_timeout(Duration::from_millis(300)).is_ok() {}
}

/// Waits for the next change, as `run` does, and has `keeper` take it.
fn next(keeper: &mut Keeper, heard: &mpsc::Receiver<Changed>) {
    let mut what = vec![heard.recv_timeout(Duration::from_secs(5)).unwrap()];
    while let Ok(more) = heard.recv_timeout(Duration::from_millis(300)) {
        what.push(more);
    }
    assert!(what.contains(&Changed::Papers));
    keeper.heard(&what);
}

#[test]
fn hears_a_cache_there_before_it_listens_and_what_is_added_after() {
    let root = std::env::temp_dir().join(format!("island-keep-early-{}", std::process::id()));
    let (cache, kept) = (root.join("cache").join("awww"), root.join("kept"));
    fs::create_dir_all(&kept).unwrap();
    note(&root, &cache, "v0.12", "DP-1", b"early");
    let (sender, heard) = mpsc::channel();
    let mut keeper = Keeper::new(kept.clone(), Some(cache.clone()), None, sender).unwrap();

    keeper.heard(&[Changed::Papers]);
    assert!(keeper.hearing && keeper.cache_heard);
    let papers = kept.join("papers");
    assert_eq!(fs::read(papers.join("DP-1.jpg")).unwrap(), b"early");

    drain(&heard);
    note(&root, &cache, "v0.12", "DP-2", b"added");
    next(&mut keeper, &heard);
    assert_eq!(fs::read(papers.join("DP-2.jpg")).unwrap(), b"added");
    drop(keeper);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn hears_awww_make_its_cache_after_it_starts_and_again() {
    let root = std::env::temp_dir().join(format!("island-keep-late-{}", std::process::id()));
    let (cache, kept) = (root.join("cache").join("awww"), root.join("kept"));
    fs::create_dir_all(&kept).unwrap();
    let (sender, heard) = mpsc::channel();
    let mut keeper = Keeper::new(kept.clone(), Some(cache.clone()), None, sender).unwrap();
    keeper.heard(&[Changed::Papers]);
    assert!(keeper.hearing && !keeper.cache_heard);
    let papers = kept.join("papers");

    note(&root, &cache, "v0.12", "DP-1", b"late");
    while !keeper.cache_heard {
        next(&mut keeper, &heard);
    }
    assert_eq!(fs::read(papers.join("DP-1.jpg")).unwrap(), b"late");

    drain(&heard);
    note(&root, &cache, "v0.12", "DP-2", b"nested");
    next(&mut keeper, &heard);
    assert_eq!(fs::read(papers.join("DP-2.jpg")).unwrap(), b"nested");

    fs::remove_dir_all(&cache).unwrap();
    drain(&heard);
    note(&root, &cache, "v0.12", "DP-3", b"again");
    next(&mut keeper, &heard);
    assert_eq!(fs::read(papers.join("DP-3.jpg")).unwrap(), b"again");

    drain(&heard);
    note(&root, &cache, "v0.12", "DP-4", b"after");
    next(&mut keeper, &heard);
    assert_eq!(fs::read(papers.join("DP-4.jpg")).unwrap(), b"after");
    drop(keeper);
    fs::remove_dir_all(root).unwrap();
}
