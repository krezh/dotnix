use std::time::{Duration, Instant};

use chrono::NaiveDate;

use super::*;

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 11, d).unwrap()
}

fn settle(motion: &mut Motion) {
    let mut now = Instant::now();
    for _ in 0..600 {
        now += Duration::from_millis(16);
        motion.advance(0.016, now);
    }
}

#[test]
fn only_one_day_is_ever_leaving() {
    let mut motion = Motion::default();
    motion.cross(day(30), day(25));
    assert_eq!(motion.agenda_from, Some(day(30)));
    assert_eq!(motion.agenda_dir, -1.0);
    motion.advance(0.05, Instant::now());
    motion.cross(day(25), day(26));
    assert_eq!(motion.agenda_from, Some(day(25)));
    assert_eq!(motion.agenda_dir, 1.0);
    assert_eq!(motion.agenda.value(), 0.0);
    settle(&mut motion);
    assert_eq!(motion.agenda_from, None);
    assert!(motion.is_settled());
}

#[test]
fn an_event_turned_round_carries_on_from_where_it_is() {
    let mut motion = Motion::default();
    motion.grow_event("a");
    motion.advance(0.1, Instant::now());
    let partway = motion.open.value();
    assert!(partway > 0.0 && partway < 1.0);
    motion.shrink_event("a".to_owned());
    assert_eq!(motion.open.value(), partway);
    motion.grow_event("a");
    assert_eq!(motion.open.value(), partway);
    assert_eq!(motion.closing, None);
    motion.shrink_event("a".to_owned());
    motion.grow_event("b");
    assert_eq!(motion.open.value(), 0.0);
    settle(&mut motion);
    assert_eq!(motion.open.value(), 1.0);
    motion.shrink_event("b".to_owned());
    settle(&mut motion);
    assert_eq!(motion.closing, None);
    assert!(motion.is_settled());
}

#[test]
fn only_new_days_grow_their_dots() {
    let mut motion = Motion::default();
    motion.marks([day(1), day(2)].into(), true);
    assert_eq!(motion.grow(day(1)), 1.0);
    motion.marks([day(1), day(2), day(3)].into(), true);
    assert_eq!(motion.grow(day(1)), 1.0);
    assert_eq!(motion.grow(day(3)), 0.0);
    settle(&mut motion);
    assert_eq!(motion.grow(day(3)), 1.0);
}

#[test]
fn calendars_added_rise_but_not_on_first_look() {
    let mut motion = Motion::default();
    motion.sources(["a".to_owned()].into(), true);
    assert_eq!(motion.rise("a"), 1.0);
    motion.sources(["a".to_owned(), "b".to_owned()].into(), true);
    assert_eq!(motion.rise("b"), 0.0);
    settle(&mut motion);
    assert_eq!(motion.rise("b"), 1.0);
}

#[test]
fn the_square_jumps_when_the_month_changes() {
    let mut motion = Motion::default();
    motion.select((2.0, 1.0), true, true);
    assert_eq!(motion.column.value(), 2.0);
    settle(&mut motion);
    motion.select((5.0, 3.0), true, false);
    assert_eq!(motion.column.value(), 2.0);
    settle(&mut motion);
    assert_eq!(motion.column.value(), 5.0);
    motion.select((0.0, 0.0), true, true);
    assert_eq!(motion.row.value(), 0.0);
}

#[test]
fn a_row_turned_round_carries_on_from_where_it_is() {
    let mut motion = Motion::default();
    assert_eq!(motion.unfolded("a", true), 1.0);
    motion.unfold("a", true);
    assert_eq!(motion.unfolded("a", true), 0.0);
    motion.advance(0.05, Instant::now());
    let partway = motion.unfolded("a", true);
    assert!(partway > 0.0 && partway < 1.0);
    motion.unfold("a", false);
    assert_eq!(motion.unfolded("a", false), partway);
    settle(&mut motion);
    assert_eq!(motion.unfolded("a", false), 0.0);
    assert!(motion.is_settled());
}

#[test]
fn days_left_without_events_shrink_their_dots_away() {
    let mut motion = Motion::default();
    motion.marks([day(1), day(2)].into(), true);
    motion.marks([day(1)].into(), true);
    assert!(motion.fading(day(2)) && !motion.fading(day(1)));
    assert_eq!(motion.grow(day(2)), 1.0);
    motion.advance(0.05, Instant::now());
    let partway = motion.grow(day(2));
    assert!(partway < 1.0);
    motion.marks([day(1), day(2)].into(), true);
    assert_eq!(motion.grow(day(2)), partway);
    settle(&mut motion);
    assert!(motion.dots.is_empty() && motion.is_settled());
}

#[test]
fn the_list_ends_where_it_was_to_scroll() {
    let mut motion = Motion::default();
    motion.seek(200.0);
    let mut now = Instant::now();
    let mut offset = 40.0;
    while let Some(seek) = &motion.seek {
        let Seek { to, share } = seek.now();
        offset += (to - offset) * share;
        now += Duration::from_millis(16);
        motion.advance(0.016, now);
    }
    assert_eq!(offset, 200.0);
}
