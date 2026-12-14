use std::time::{Duration, Instant};

use super::{Pace, interval};

#[test]
fn a_frame_lasts_a_whole_number_of_refreshes() {
    let refreshes =
        |fps, rate: i32| interval(Some(fps), rate).as_secs_f64() * f64::from(rate) / 1000.0;
    assert!((refreshes(60, 143_998) - 2.0).abs() < 1e-6);
    assert!((refreshes(60, 239_970) - 4.0).abs() < 1e-6);
    assert!((refreshes(240, 59_940) - 1.0).abs() < 1e-6);
}

#[test]
fn without_a_limit_the_next_frame_is_due_at_once() {
    let start = Instant::now();
    let mut pace = Pace::new(interval(None, 143_998), start);
    let drawn = start + Duration::from_millis(5);
    pace.drawn(drawn);
    assert_eq!(pace.due(), drawn);
}

#[test]
fn a_late_frame_puts_the_next_off_only_once_it_is_a_whole_one_late() {
    let start = Instant::now();
    let frame = Duration::from_millis(16);
    let mut pace = Pace::new(frame, start);
    pace.drawn(start + Duration::from_millis(3));
    assert_eq!(pace.next, start + frame);
    pace.drawn(start + Duration::from_millis(100));
    assert_eq!(pace.next, start + Duration::from_millis(116));
}
