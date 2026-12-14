use std::path::PathBuf;

use image::{Rgba, RgbaImage};

use super::{Note, Resize, framed, parse, relocated, source};

#[test]
fn notes_kept_elsewhere_are_read_only_where_they_are() {
    let root = std::env::temp_dir().join(format!("island-source-{}", std::process::id()));
    let (kept, cache) = (root.join("kept"), root.join("awww"));
    let fallback = || Some(cache.clone());
    assert_eq!(source(Some(kept.clone()), fallback), Some(cache.clone()));
    assert_eq!(source(None, fallback), Some(cache.clone()));
    std::fs::create_dir_all(&kept).unwrap();
    assert_eq!(source(Some(kept.clone()), fallback), Some(kept));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_note_is_read_as_awww_writes_it() {
    let note = parse(b"\0crop:center\0Lanczos3\0/nix/store/walls/sunset.jpg").unwrap();
    assert_eq!(note.path, PathBuf::from("/nix/store/walls/sunset.jpg"));
    assert_eq!(note.resize, Resize::Crop);
    assert_eq!(note.gravity, (1, 1));
    let note = parse(b"\0crop:bottom-right\0Lanczos3\0/a.png").unwrap();
    assert_eq!(note.gravity, (2, 2));
}

#[test]
fn half_written_notes_are_ignored() {
    assert_eq!(parse(b""), None);
    assert_eq!(parse(b"\0crop:center\0Lanczos3\0"), None);
}

#[test]
fn cropping_fills_the_screen_and_fitting_leaves_bars() {
    let white = RgbaImage::from_pixel(40, 10, Rgba([255; 4]));
    let note = |resize| Note {
        path: PathBuf::new(),
        gravity: (1, 1),
        resize,
    };
    let cropped = framed(white.clone(), (20, 20), &note(Resize::Crop));
    assert_eq!(cropped.dimensions(), (20, 20));
    assert!(cropped.pixels().all(|pixel| pixel.0 == [255; 4]));
    let fitted = framed(white, (20, 20), &note(Resize::Fit));
    assert_eq!(fitted.get_pixel(10, 0).0, [0, 0, 0, 255]);
    assert_eq!(fitted.get_pixel(10, 10).0, [255; 4]);
}

#[test]
fn a_note_can_name_another_picture() {
    let note = b"\0crop:top\0Lanczos3\0/home/me/walls/a.jpg";
    let moved = relocated(note, std::path::Path::new("/var/cache/kept/DP-1.jpg"));
    let read = parse(&moved).unwrap();
    assert_eq!(read.path, PathBuf::from("/var/cache/kept/DP-1.jpg"));
    assert_eq!(read.gravity, (1, 0));
}
