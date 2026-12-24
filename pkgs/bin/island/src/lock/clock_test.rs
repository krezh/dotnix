use std::time::{Duration, Instant};

use chrono::{Local, TimeZone};

use super::{Clock, words};
use crate::components::figures::TURNING;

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
    let coming: Vec<usize> = clock
        .figures
        .pieces(now)
        .iter()
        .filter(|piece| piece.strength == 0.0)
        .map(|piece| piece.at)
        .collect();
    assert_eq!(coming, [3, 4]);
    assert!(clock.turning(now));
    assert!(!clock.turning(now + TURNING));
}

#[test]
fn it_wakes_as_the_minute_ends() {
    let late = Local.with_ymd_and_hms(2026, 12, 16, 18, 24, 59).unwrap();
    assert_eq!(Clock::next(&late), Duration::from_secs(1));
}
