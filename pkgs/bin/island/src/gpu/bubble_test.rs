use std::{
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

use super::Bubble;
use crate::{
    bar_widget::Press,
    config::{Side, Widget},
    gpu::widget::{Drawn, Hit, Tint},
};

#[test]
fn aim_retargets_width_smoothly_when_animated() {
    let mut bubble = Bubble::new();
    let disk = Widget("disk");
    bubble.aim(&[(disk, 38.0, Side::Left)], &[], (true, false), true);
    let body = [500.0, 8.0, 100.0, 38.0];
    let chain = bubble.chain(body, (0.0, 1000.0), (false, true), 1.0);
    assert_eq!(chain.len(), 1);
    assert!((chain[0].width - 38.0).abs() < 0.01);

    bubble.aim(&[(disk, 96.0, Side::Left)], &[], (true, false), true);
    let mut now = Instant::now();
    now += Duration::from_millis(16);
    bubble.advance(0.016, now);
    let chain = bubble.chain(body, (0.0, 1000.0), (false, true), 1.0);
    assert!(chain[0].width > 38.0 && chain[0].width < 96.0);
    assert!(!bubble.is_settled());
}

#[test]
fn shift_view_moves_rects_and_splits_together() {
    let mut bubble = Bubble::new();
    let disk = Widget("disk");
    bubble.aim(&[(disk, 40.0, Side::Left)], &[], (true, false), false);
    let body = [500.0, 8.0, 100.0, 38.0];
    let mut chain = bubble.chain(body, (0.0, 1000.0), (false, true), 1.0);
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
    bubble.aim(&[(disk, 38.0, Side::Left)], &[], (true, false), false);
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

#[test]
fn droplets_split_off_both_ends_at_once() {
    let mut bubble = Bubble::new();
    let (media, notifications) = (Widget("media"), Widget("notifications"));
    let carried = [
        (media, 80.0, Side::Left),
        (notifications, 40.0, Side::Right),
    ];
    bubble.aim(&carried, &[], (true, false), false);
    let body = [500.0, 8.0, 100.0, 38.0];
    let chain = bubble.chain(body, (0.0, 1000.0), (false, true), 1.0);
    assert_eq!((chain[0].x, chain[0].anchor), (408.0, 500.0));
    assert_eq!((chain[1].x, chain[1].anchor), (612.0, 600.0));
    assert!(chain.iter().all(|split| split.cut.is_none()));
}

#[test]
fn a_droplet_gives_its_glass_to_its_panel_and_gets_it_back() {
    let mut bubble = Bubble::new();
    let media = Widget("media");
    let carried = [(media, 80.0, Side::Left)];
    let body = [500.0, 8.0, 100.0, 38.0];
    let room = (0.0, 1000.0);
    bubble.aim(&carried, &[], (true, false), false);
    bubble.chain(body, room, (false, true), 1.0);

    assert_eq!(bubble.take_off(&[media]), Some((408.0, 488.0)));
    bubble.aim(&carried, &[media], (false, false), true);
    assert!(bubble.chain(body, room, (true, false), 1.0).is_empty());
    assert!(!bubble.landing());

    bubble.come_back(true, Some(carried[0]));
    bubble.aim(&carried, &[], (false, false), true);
    assert!(bubble.landing());
    assert_eq!(bubble.rest((500.0, 600.0), 8.0, 1.0), Some((408.0, 488.0)));
    assert!(bubble.chain(body, room, (false, false), 1.0).is_empty());
    assert!(bubble.rects().is_empty());

    bubble.land();
    let chain = bubble.chain(body, room, (false, true), 1.0);
    assert_eq!((chain[0].x, chain[0].width), (408.0, 80.0));
}

#[test]
fn a_panel_opened_on_the_way_back_leaves_no_droplet_waiting() {
    let mut bubble = Bubble::new();
    let media = Widget("media");
    let carried = [(media, 80.0, Side::Left)];
    let body = [500.0, 8.0, 100.0, 38.0];
    bubble.aim(&carried, &[], (true, false), false);
    bubble.chain(body, (0.0, 1000.0), (false, true), 1.0);
    bubble.take_off(&[media]);
    bubble.come_back(true, Some(carried[0]));
    bubble.come_back(false, None);
    assert!(!bubble.landing());
}

#[test]
fn all_of_a_droplet_answers_as_its_widget() {
    let hit = |rect: [f32; 4], clicks: bool| Hit {
        rect,
        tint: Tint::None,
        tip: None,
        on_click: clicks.then(|| -> Press { Rc::new(|_, _| {}) }),
        on_right: None,
        on_middle: None,
        on_scroll: None,
        holds_press: false,
        pressable: clicks,
    };
    let bell = Widget("notifications");
    let mut drawn = Drawn::default();
    drawn.width = 40.0;
    // The widget, and the count in it, which does nothing of its own.
    drawn.hits = vec![
        hit([0.0, 0.0, 40.0, 28.0], true),
        hit([24.0, 0.0, 12.0, 28.0], false),
    ];
    let carried = HashMap::from([(bell, (drawn, true))]);
    let mut bubble = Bubble::new();
    bubble.aim(&[(bell, 60.0, Side::Left)], &[], (true, false), false);
    bubble.chain([500.0, 8.0, 100.0, 38.0], (0.0, 1000.0), (false, true), 1.0);
    let glass = [0.0, 0.0, 1000.0, 100.0];
    bubble.sprites(&carried, 1.0, (19.0, 2.0), glass, |_| 1.0, &mut Vec::new());
    let whole = bubble.rects()[0];
    let [x, y, w, h] = whole;
    for share in [0.02, 0.25, 0.5, 0.65, 0.75, 0.98] {
        for down in [0.05, 0.5, 0.95] {
            let at = (x + w * share, y + h * down);
            let found = bubble.answer_at(&carried, at, |hit| hit.on_click.is_some().then_some(()));
            assert_eq!(found, Some(((), whole)), "{share} along, {down} down");
        }
    }
}
