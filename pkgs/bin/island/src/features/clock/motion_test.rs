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
fn opening_another_folds_the_first() {
    let mut motion = Motion::default();
    motion.open(None, Some("a"));
    motion.advance(0.2, Instant::now());
    motion.open(Some("a".to_owned()), Some("b"));
    assert_eq!(
        motion.closing.as_ref().map(|(key, _)| key.as_str()),
        Some("a")
    );
    settle(&mut motion);
    assert!(motion.closing.is_none());
    assert_eq!(motion.open.value(), 1.0);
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
