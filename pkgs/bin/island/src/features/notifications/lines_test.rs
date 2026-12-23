use std::{sync::Arc, time::SystemTime};

use super::{super::notification::Expire, *};
use crate::{bar::WIDGET_H, features::notifications::notification::Notification};

fn missed(id: u32, critical: bool) -> Notification {
    Notification {
        id,
        app: "App".to_owned(),
        summary: String::new(),
        body: String::new(),
        critical,
        icon: None,
        image: None,
        lead: None,
        transient: false,
        resident: false,
        expire: Expire::Default,
        actions: Vec::new(),
        received: SystemTime::now(),
        posted: None,
    }
}

fn state(missed: Vec<Notification>, dnd: bool) -> State {
    State {
        missed: Arc::new(missed),
        dnd,
        ..State::default()
    }
}

#[test]
fn a_line_for_each_missed_up_to_four_and_two_at_rest() {
    assert_eq!(layout(0).len(), 2);
    for count in 1..=MOST {
        assert_eq!(layout(count).len(), count);
    }
    assert_eq!(layout(12).len(), MOST);
}

#[test]
fn every_line_sits_on_the_widgets_whole_pixels() {
    for count in 0..=MOST {
        for (top, width) in layout(count) {
            let top = top + (WIDGET_H - BOX) / 2.0;
            assert_eq!(top.fract(), 0.0, "{count} lines: {top}");
            assert!(top >= 0.0 && top + THICK <= WIDGET_H && width <= BOX);
        }
    }
}

#[test]
fn a_critical_one_leads() {
    let state = state(
        vec![missed(3, false), missed(2, true), missed(1, false)],
        false,
    );
    let marks = marks(&state);
    assert_eq!(marks[0], (2, CRITICAL));
    assert_eq!((marks[1].0, marks[2].0), (3, 1));
}

#[test]
fn do_not_disturb_greys_all_but_the_critical() {
    let state = state(vec![missed(2, false), missed(1, true)], true);
    assert_eq!(marks(&state), [(1, CRITICAL), (2, OVERLAY1)]);
}

#[test]
fn the_slash_cuts_the_line_it_crosses() {
    assert_eq!(pieces(5.0, 15.0, 0.0), [(0.0, 15.0)]);
    let cut = pieces(6.5, 15.0, 1.0);
    assert_eq!(cut.len(), 2);
    assert!(cut[0].1 < 6.5 && cut[1].0 > 6.5);
    assert_eq!(pieces(5.0, 15.0, 1.0).len(), 1, "no speck beside it");
}

#[test]
fn a_line_keeps_its_place_as_others_come_and_go() {
    let mut lines = Lines::default();
    lines.show(&state(vec![missed(1, false)], false), true);
    lines.show(
        &state(vec![missed(2, false), missed(1, false)], false),
        true,
    );
    assert_eq!(lines.lines.len(), 2);
    assert_eq!(lines.lines[0].key, Key::Missed(1));
    assert!(lines.lines[0].y.target() > lines.lines[1].y.target());
    assert!(!lines.is_settled());
}

#[test]
fn the_count_shows_only_past_four() {
    let many = |count: u32| (1..=count).map(|id| missed(id, false)).collect();
    let mut lines = Lines::default();
    lines.show(&state(many(4), false), false);
    assert_eq!(lines.many(), 0.0);
    lines.show(&state(many(12), false), false);
    assert_eq!((lines.many(), lines.count), (1.0, 12));
}
