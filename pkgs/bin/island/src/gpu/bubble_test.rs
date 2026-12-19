use std::time::{Duration, Instant};

use super::Bubble;
use crate::config::{Side, Widget};

#[test]
fn aim_retargets_width_smoothly_when_animated() {
    let mut bubble = Bubble::new();
    let disk = Widget("disk");
    bubble.aim(&[(disk, 38.0)], &[], (true, false), true);
    let body = [500.0, 8.0, 100.0, 38.0];
    let chain = bubble.chain(body, Side::Left, (0.0, 1000.0), (false, true), 1.0);
    assert_eq!(chain.len(), 1);
    assert!((chain[0].width - 38.0).abs() < 0.01);

    bubble.aim(&[(disk, 96.0)], &[], (true, false), true);
    let mut now = Instant::now();
    now += Duration::from_millis(16);
    bubble.advance(0.016, now);
    let chain = bubble.chain(body, Side::Left, (0.0, 1000.0), (false, true), 1.0);
    assert!(chain[0].width > 38.0 && chain[0].width < 96.0);
    assert!(!bubble.is_settled());
}

#[test]
fn shift_view_moves_rects_and_splits_together() {
    let mut bubble = Bubble::new();
    let disk = Widget("disk");
    bubble.aim(&[(disk, 40.0)], &[], (true, false), false);
    let body = [500.0, 8.0, 100.0, 38.0];
    let mut chain = bubble.chain(body, Side::Left, (0.0, 1000.0), (false, true), 1.0);
    let before_rect = bubble.rects()[0];
    let before_x = chain[0].x;
    let before_anchor = chain[0].anchor;

    bubble.shift_view(25.0, &mut chain);

    assert_eq!(chain[0].x, before_x + 25.0);
    assert_eq!(chain[0].anchor, before_anchor + 25.0);
    assert_eq!(bubble.rects()[0][0], before_rect[0] + 25.0);
}

#[test]
fn is_empty_tracks_active_and_leaving_droplets() {
    let mut bubble = Bubble::new();
    assert!(bubble.is_empty());

    let disk = Widget("disk");
    bubble.aim(&[(disk, 38.0)], &[], (true, false), false);
    assert!(!bubble.is_empty());

    bubble.aim(&[], &[], (true, false), true);
    assert!(!bubble.is_empty());

    let mut now = Instant::now();
    for _ in 0..200 {
        now += Duration::from_millis(16);
        bubble.advance(0.016, now);
        if bubble.is_empty() {
            break;
        }
    }
    assert!(bubble.is_empty());
}
