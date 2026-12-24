use std::collections::HashSet;

use super::*;
use crate::features::clock::{events::When, testing::plain};

fn results(upcoming: &[&str], past: &[&str]) -> Found {
    let keys = |keys: &[&str]| keys.iter().map(|key| (*key).to_owned()).collect();
    Found {
        events: HashSet::new(),
        upcoming: keys(upcoming),
        past: keys(past),
    }
}

fn settle(list: &mut List) {
    let mut now = Instant::now();
    for _ in 0..600 {
        now += Duration::from_millis(16);
        list.advance(0.016, now);
    }
}

#[test]
fn what_is_found_stands_under_its_captions() {
    let spots = found(&results(&["a", "b"], &["c"]));
    let at: Vec<f32> = spots.iter().map(|spot| spot.y).collect();
    assert_eq!(at, [0.0, 26.0, 90.0, 156.0, 182.0]);
    assert_eq!(spots[3].line, Line::Caption("Past"));
    assert_eq!(found(&results(&[], &[]))[0].line, Line::NothingFound);
}

#[test]
fn a_day_lists_its_events_or_that_there_are_none() {
    let today = NaiveDate::from_ymd_opt(2026, 11, 23).unwrap();
    let mut calendar = Calendar::default();
    assert_eq!(day(&calendar, today)[0].line, Line::NoEvents(today));
    calendar.events = vec![
        plain("a", When::Days(today, today)),
        plain("b", When::Days(today, today)),
    ];
    let at: Vec<f32> = day(&calendar, today).iter().map(|spot| spot.y).collect();
    assert_eq!(at, [0.0, ROW_H + BLOCK_GAP]);
}

#[test]
fn lines_kept_glide_and_the_rest_fade() {
    let mut list = List::resting(found(&results(&["a", "b"], &[])), String::new());
    list.aim(found(&results(&["b", "c"], &[])));
    let row = |list: &List, key: &str| {
        let line = Line::Event(key.to_owned());
        let row = list.rows.iter().find(|row| row.line == line).unwrap();
        (row.y.value(), row.shown.value(), row.leaving)
    };
    assert_eq!(row(&list, "b"), (90.0, 1.0, false));
    assert_eq!(row(&list, "c"), (90.0, 0.0, false));
    assert_eq!(row(&list, "a"), (26.0, 1.0, true));
    assert_eq!(list.place("b"), Some(26.0));
    assert_eq!(list.place("a"), None);
    settle(&mut list);
    assert!(list.is_settled());
    assert_eq!(list.rows.len(), 3);
    assert_eq!(row(&list, "b"), (26.0, 1.0, false));
    assert_eq!(list.height(), 90.0 + ROW_H);
}

#[test]
fn a_line_on_its_way_out_comes_back_from_where_it_is() {
    let mut list = List::resting(found(&results(&["a"], &[])), String::new());
    list.aim(found(&results(&[], &[])));
    list.advance(0.02, Instant::now());
    let line = Line::Event("a".to_owned());
    let shown = |list: &List| {
        let row = list.rows.iter().find(|row| row.line == line).unwrap();
        row.shown.value()
    };
    let partway = shown(&list);
    assert!(partway > 0.0 && partway < 1.0);
    list.aim(found(&results(&["a"], &[])));
    assert_eq!(shown(&list), partway);
    settle(&mut list);
    assert_eq!(list.rows.len(), 2);
}
