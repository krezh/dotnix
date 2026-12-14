use std::time::Duration;

use super::{Kind, Transition};
use crate::gpu::{Coming, Reveal};

fn at(transition: Transition, seconds: f32) -> Reveal {
    transition.reveal(Duration::from_secs_f32(seconds))
}

#[test]
fn it_starts_with_nothing_and_ends_whole() {
    let grow = Transition::default();
    let start = at(grow, 0.0);
    assert_eq!((start.front, start.back), (0.0, 0.0));
    assert_eq!(at(grow, 3.1), Reveal::WHOLE);
}

#[test]
fn the_front_leads_by_the_frames_a_pixel_takes() {
    let middle = at(Transition::default(), 1.5);
    assert!(middle.front > middle.back);
    assert!(middle.front - middle.back < 0.1);
}

#[test]
fn awww_names_wipes_by_where_they_start() {
    let way = |kind| {
        let transition = Transition {
            kind,
            ..Transition::default()
        };
        match at(transition, 1.0).coming {
            Coming::Along(way) => way.map(|side| side.round() as i32),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(way(Kind::Left), [1, 0]);
    assert_eq!(way(Kind::Right), [-1, 0]);
    assert_eq!(way(Kind::Top), [0, 1]);
    assert_eq!(way(Kind::Bottom), [0, -1]);
}

#[test]
fn none_comes_at_once() {
    let none = Transition {
        kind: Kind::None,
        ..Transition::default()
    };
    assert_eq!(at(none, 0.0), Reveal::WHOLE);
}
