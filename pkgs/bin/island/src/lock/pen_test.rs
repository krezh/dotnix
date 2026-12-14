use super::{RUNG, rung};

#[test]
fn things_are_made_no_smaller_than_they_show() {
    for step in 1..=100 {
        let by = step as f32 / 100.0;
        let made = rung(100.0, by);
        assert!(made >= 100.0 * by - 0.1, "{by}: {made}");
        assert!(made <= 100.0 * by.max(0.02) * RUNG * 1.01, "{by}: {made}");
    }
}

#[test]
fn full_size_is_made_full_size() {
    assert_eq!(rung(170.0, 1.0), 170.0);
    assert_eq!(rung(170.0, 1.2), 170.0);
    assert!(rung(26.0, 1.35) > 26.0 * 1.35);
}
