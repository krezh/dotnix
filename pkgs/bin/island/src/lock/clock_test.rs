use std::time::{Duration, Instant};

use chrono::{Local, TimeZone};

use super::{Clock, TURNING, eased, words};

#[test]
fn the_date_grows_out_of_the_bars() {
    let day = Local.with_ymd_and_hms(2026, 12, 16, 18, 24, 0).unwrap();
    let words = words(&day);
    assert_eq!(words.concat(), "Wednesday, 16 December");
    assert_eq!(format!("{}{}", words[0], words[2]), "Wed 16");
}

#[test]
fn only_figures_that_change_turn() {
    let mut clock = Clock::new();
    let first = Local.with_ymd_and_hms(2026, 12, 16, 18, 29, 0).unwrap();
    clock.tick(&first, None);
    let now = Instant::now();
    assert!(!clock.tick(&first, Some(now)));
    let next = Local.with_ymd_and_hms(2026, 12, 16, 18, 30, 0).unwrap();
    assert!(clock.tick(&next, Some(now)));
    let turned: Vec<bool> = clock
        .figures
        .iter()
        .map(|figure| figure.since.is_some())
        .collect();
    assert_eq!(turned, [false, false, false, true, true]);
    assert!(clock.turning(now));
    assert!(!clock.turning(now + TURNING));
}

#[test]
fn it_wakes_as_the_minute_ends() {
    let late = Local.with_ymd_and_hms(2026, 12, 16, 18, 24, 59).unwrap();
    assert_eq!(Clock::next(&late), Duration::from_secs(1));
}

#[test]
fn the_curve_runs_from_nothing_to_whole() {
    assert!(eased(0.0) < 0.01);
    assert!(eased(0.3) > 0.6);
    assert!(eased(1.0) > 0.99);
}
