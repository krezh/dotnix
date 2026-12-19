use std::time::Duration;

use crate::time::poll_timeout;

fn poll_timeout_ms(left: Duration) -> u128 {
    Duration::try_from(poll_timeout(left)).unwrap().as_millis()
}

#[test]
fn poll_timeout_ms_rounds_up_and_clamps_without_wrapping() {
    assert_eq!(poll_timeout_ms(Duration::ZERO), 0);
    assert_eq!(poll_timeout_ms(Duration::from_nanos(1)), 1);
    assert_eq!(poll_timeout_ms(Duration::from_millis(1)), 1);
    assert_eq!(poll_timeout_ms(Duration::from_micros(1_500)), 2);
    assert_eq!(
        poll_timeout_ms(Duration::from_secs(30 * 24 * 3600)),
        i32::MAX as u128
    );
    assert_eq!(poll_timeout_ms(Duration::MAX), i32::MAX as u128);
}
