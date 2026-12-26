use super::*;

#[test]
fn shelves_stop_at_the_bottom_of_the_atlas() {
    let side = atlas_side();
    let mut shelves = Shelves::default();
    assert!(shelves.place(side / 2, side / 2).is_some());
    assert!(shelves.place(side / 2 - 1, 10).is_some());
    assert!(shelves.place(10, side / 2).is_none());
}

#[test]
fn nothing_is_emptied_until_something_did_not_fit() {
    let mut painter = Painter::new();
    assert_eq!(painter.reclaim_at(), None);
    assert!(!painter.reclaim(Instant::now(), None));
}

#[test]
fn emptying_starts_the_atlas_over() {
    let now = Instant::now();
    let mut painter = Painter::new();
    painter.glow_room();
    painter.drawings.insert(
        "drawing".to_owned(),
        Entry {
            x: 0,
            y: 0,
            w: 1,
            h: 1,
            left: 0,
            top: 0,
            colored: false,
        },
    );
    painter.full = true;
    assert!(painter.reclaim(now, None));
    assert_eq!(painter.reclaim_at(), None);
    assert!(painter.drawings.is_empty());
    assert!(painter.glows.is_empty());
    assert_eq!(painter.shelves.place(1, 1), Some((0, 0)));
}

#[test]
fn what_cannot_fit_empties_the_atlas_only_so_often() {
    let now = Instant::now();
    let mut painter = Painter::new();
    painter.full = true;
    assert!(painter.reclaim(now, None));
    painter.full = true;
    assert!(!painter.reclaim(now, None));
    assert_eq!(painter.reclaim_at(), Some(now + RECLAIM_EVERY));
    assert!(painter.reclaim(now + RECLAIM_EVERY, None));
}

#[test]
fn what_is_bigger_than_the_atlas_never_fits() {
    let side = MOST_ATLAS;
    assert!(Shelves::fits(side - 1, side - 1));
    assert!(!Shelves::fits(side, 1));
    assert!(!Shelves::fits(1, side));
}

#[test]
fn a_clear_pixel_of_a_colored_glyph_adds_nothing() {
    assert_eq!(premultiplied(&[200, 100, 50, 0]), [0, 0, 0, 0]);
    assert_eq!(premultiplied(&[200, 100, 50, 255]), [200, 100, 50, 255]);
    assert_eq!(premultiplied(&[200, 100, 50, 128]), [100, 50, 25, 128]);
}

#[test]
fn a_symbol_is_the_mean_of_what_was_drawn_at_twice_its_size() {
    let pixel = |alpha: u8| [0, 0, 0, alpha];
    let rgba: Vec<u8> = [255, 255, 0, 0, 255, 255, 0, 0, 0, 0, 255, 0, 0, 0, 255, 255]
        .into_iter()
        .flat_map(pixel)
        .collect();
    assert_eq!(
        halved(&rgba, 2),
        [[255; 4], [0; 4], [0; 4], [191; 4]].concat()
    );
}

#[test]
fn pictures_made_ahead_are_kept_without_drawing_anything_again() {
    let mut painter = Painter::new();
    let paths = ["/nix/store/first.png", "/nix/store/second.png"].map(PathBuf::from);
    painter.make_ahead(&paths, 30.0, 1.5);
    let mut cx = Context::from_waker(std::task::Waker::noop());
    let deadline = Instant::now() + Duration::from_secs(10);
    while painter.rasters.len() < paths.len() {
        assert!(Instant::now() < deadline);
        assert!(!painter.receive(&mut cx));
        std::thread::sleep(Duration::from_millis(1));
    }
    for path in &paths {
        let key = file_key(path, Framing::Contain, (45, 45));
        assert!(painter.rasters.contains_key(&key));
    }
    assert!(painter.ahead.is_empty());
}

#[test]
fn a_picture_made_ahead_is_left_on_disk_rather_than_in_memory() {
    let path = std::env::temp_dir().join(format!("island-ahead-{}.png", std::process::id()));
    image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 255]))
        .save(&path)
        .unwrap();
    let mut painter = Painter::new();
    let key = file_key(&path, Framing::Contain, (4, 4));
    painter.make_ahead(std::slice::from_ref(&path), 4.0, 1.0);
    let mut cx = Context::from_waker(std::task::Waker::noop());
    let deadline = Instant::now() + Duration::from_secs(10);
    while !painter.on_disk.contains(&key) {
        assert!(Instant::now() < deadline);
        assert!(!painter.receive(&mut cx));
        std::thread::sleep(Duration::from_millis(1));
    }
    std::fs::remove_file(&path).unwrap();
    assert!(painter.rasters.is_empty());
    assert_eq!(
        painter.cache.load(&key).unwrap(),
        [255, 0, 0, 255].repeat(16)
    );
}
