use std::{fs, os::unix::fs::symlink};

use super::*;
use crate::testing::scratch;

#[test]
fn a_link_s_last_part_names_its_file() {
    assert_eq!(
        name_in("https://h.org/a/My%20File.iso?key=1#x"),
        "My File.iso"
    );
    assert_eq!(name_in("https://h.org/a/"), "a");
    assert_eq!(name_in("sftp://me:secret@h.org"), "h.org");
    assert_eq!(name_in("https://h.org/%zz"), "%zz");
}

#[test]
fn a_name_cannot_turn_the_text_around() {
    assert_eq!(shown("a\u{202e}gpj.exe\n"), "agpj.exe");
}

#[test]
fn a_file_s_ending_says_what_it_is() {
    assert_eq!(Kind::of("nixos.ISO"), Kind::Disc);
    assert_eq!(Kind::of("a.tar.gz"), Kind::Archive);
    assert_eq!(Kind::of("a.mkv"), Kind::Film);
    assert_eq!(Kind::of("iso"), Kind::Other);
}

#[test]
fn only_a_plain_file_right_in_the_folder_is_discarded() {
    let dir = scratch("downloads-discard");
    let inner = dir.join("inner");
    fs::create_dir(&inner).unwrap();
    let (part, deeper, link) = (dir.join("part"), inner.join("kept"), dir.join("link"));
    fs::write(&part, "x").unwrap();
    fs::write(&deeper, "x").unwrap();
    symlink(&deeper, &link).unwrap();
    discard(&deeper, &dir);
    discard(&dir.join("inner/../inner/kept"), &dir);
    discard(&link, &dir);
    discard(&inner, &dir);
    assert!(deeper.exists() && link.exists() && part.exists());
    discard(&part, &dir);
    assert!(!part.exists());
}

#[test]
fn a_file_put_in_another_s_place_is_told_apart() {
    let path = scratch("downloads-left").join("file");
    fs::write(&path, "one").unwrap();
    let left = Left::at(&path).unwrap();
    assert_eq!(Left::at(&path), Some(left));
    let other = path.with_extension("new");
    fs::write(&other, "two").unwrap();
    fs::rename(&other, &path).unwrap();
    assert_ne!(Left::at(&path), Some(left));
}
