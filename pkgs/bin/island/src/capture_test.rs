use super::{News, Shots, frame_news, key, pick_free_slot, shared_fits, should_skip_undamaged};
use crate::{
    picture::Picture,
    share::{Lease, XRGB8888},
};

#[test]
fn identifiers_compare_without_case_prefix_or_leading_zeros() {
    assert_eq!(key("0x0000180000F4"), "180000f4");
    assert_eq!(key("180000f4"), "180000f4");
}

#[test]
fn a_window_is_found_by_its_app_and_title_when_its_identifier_is_not() {
    let mut shots = Shots::default();
    let picture = Picture::pixels(image::RgbaImage::new(1, 1));
    shots.pictures.insert("ab".to_owned(), picture.clone());
    shots
        .named
        .insert(("zen".to_owned(), "Docs".to_owned()), "ab".to_owned());
    assert!(shots.of("ab", "", "") == Some(&picture));
    assert!(shots.of("other", "zen", "Docs") == Some(&picture));
    assert!(shots.of("other", "zen", "Mail").is_none());
}

#[test]
fn pick_free_slot_waits_when_both_slots_are_leased() {
    let slots = [Lease::new(None), Lease::new(None)];
    let pick = |last| pick_free_slot(slots.each_ref().map(Lease::is_free), last);
    assert_eq!(pick(1), Some(0));

    let hold0 = slots[0].acquire();
    assert_eq!(pick(0), Some(1));
    assert_eq!(pick(1), Some(1));
    let hold1 = slots[1].acquire();
    assert_eq!(pick(1), None);
    drop(hold0);
    assert_eq!(pick(1), Some(0));
    drop(hold1);
    assert_eq!(pick(0), Some(1));
}

#[test]
fn shared_fits_invalidates_on_generation_poison_or_modifier_change() {
    let formats = vec![(XRGB8888, vec![1, 2])];
    assert!(shared_fits(
        (100, 100),
        [1, 2],
        [1, 1],
        XRGB8888,
        false,
        (100, 100),
        1,
        &formats
    ));
    assert!(!shared_fits(
        (100, 100),
        [1, 2],
        [1, 1],
        XRGB8888,
        false,
        (100, 100),
        2,
        &formats
    ));
    assert!(!shared_fits(
        (100, 100),
        [1, 2],
        [1, 2],
        XRGB8888,
        false,
        (100, 100),
        2,
        &formats
    ));
    assert!(!shared_fits(
        (100, 100),
        [1, 2],
        [1, 1],
        XRGB8888,
        true,
        (100, 100),
        1,
        &formats
    ));
    assert!(!shared_fits(
        (100, 100),
        [1, 3],
        [1, 1],
        XRGB8888,
        false,
        (100, 100),
        1,
        &formats
    ));
}

#[test]
fn undamaged_frame_is_not_skipped_after_generation_rollover() {
    assert!(should_skip_undamaged(false, true, true, 2, 2));
    assert!(!should_skip_undamaged(false, true, true, 1, 2));
    assert!(!should_skip_undamaged(true, true, true, 2, 2));
    assert!(!should_skip_undamaged(false, false, true, 2, 2));
    assert!(!should_skip_undamaged(false, true, false, 2, 2));
}

#[test]
fn frame_news_changes_on_first_frame_and_generation_rollover() {
    assert_eq!(frame_news(false, false), News::Changed);
    assert_eq!(frame_news(false, true), News::Changed);
    assert_eq!(frame_news(true, true), News::Changed);
    assert_eq!(frame_news(true, false), News::Moved);
}
