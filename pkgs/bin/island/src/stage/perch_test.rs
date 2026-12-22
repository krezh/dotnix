use std::time::{Duration, Instant};

use super::{ARRIVE, Perches, REST};

const LATER: Duration = Duration::from_millis(10);

#[test]
fn it_comes_in_as_its_glyph_opens_then_rests() {
    let mut perches = Perches::default();
    let start = Instant::now();
    assert_eq!(
        perches.look("disk", 1, start),
        (false, Some(start + ARRIVE))
    );
    let opened = start + ARRIVE;
    assert_eq!(perches.look("disk", 1, opened), (true, Some(opened + REST)));
    assert_eq!(perches.look("disk", 1, opened + REST), (false, None));
}

#[test]
fn a_change_opens_it_again_for_a_while() {
    let mut perches = Perches::default();
    let start = Instant::now();
    perches.look("disk", 1, start);
    let resting = start + ARRIVE + REST + LATER;
    assert_eq!(perches.look("disk", 1, resting), (false, None));
    assert_eq!(
        perches.look("disk", 2, resting),
        (true, Some(resting + REST))
    );
}

#[test]
fn a_change_while_coming_in_still_waits_to_open() {
    let mut perches = Perches::default();
    let start = Instant::now();
    perches.look("disk", 1, start);
    assert_eq!(
        perches.look("disk", 2, start + LATER),
        (false, Some(start + ARRIVE))
    );
}

#[test]
fn a_forgotten_one_comes_in_afresh() {
    let mut perches = Perches::default();
    let start = Instant::now();
    perches.look("disk", 1, start);
    perches.forget("disk");
    let again = start + REST;
    assert_eq!(
        perches.look("disk", 1, again),
        (false, Some(again + ARRIVE))
    );
}

#[test]
fn reveal_opens_then_reports_once_folded_shut() {
    let mut perches = Perches::default();
    let start = Instant::now();
    perches.look("disk", 1, start);
    assert_eq!(perches.reveal("disk"), 0.0);
    assert!(perches.is_settled());

    let opened = start + ARRIVE;
    perches.look("disk", 1, opened);
    assert!(!perches.is_settled());
    let mut now = opened;
    for _ in 0..4 {
        now += Duration::from_millis(16);
        assert!(perches.advance(0.016, now).is_empty());
    }
    assert!(perches.reveal("disk") > 0.0);

    let folded_at = opened + REST;
    perches.look("disk", 1, folded_at);
    assert!(!perches.is_settled());
    let mut now = folded_at;
    let mut reported = Vec::new();
    for _ in 0..120 {
        now += Duration::from_millis(16);
        reported.extend(perches.advance(0.016, now));
        if perches.is_settled() {
            break;
        }
    }
    assert!(perches.is_settled());
    assert_eq!(perches.reveal("disk"), 0.0);
    assert_eq!(reported, vec!["disk"]);
    assert!(
        perches
            .advance(0.016, now + Duration::from_millis(16))
            .is_empty()
    );
}
