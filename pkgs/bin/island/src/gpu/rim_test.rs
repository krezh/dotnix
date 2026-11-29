use super::{GAP, lit, spans};

#[test]
fn lengths_share_the_track_with_a_gap_between_each() {
    let laid = spans(&[1.0, 1.0, 1.0], 300.0 - 2.0 * GAP);
    assert_eq!(laid.len(), 3);
    assert!((laid[0].0 - 0.0).abs() < 1e-3);
    assert!((laid[2].1 - (300.0 - 2.0 * GAP)).abs() < 1e-3);
    for pair in laid.windows(2) {
        assert!((pair[1].0 - pair[0].1 - GAP).abs() < 1e-3);
        assert!(((pair[0].1 - pair[0].0) - (pair[1].1 - pair[1].0)).abs() < 1e-3);
    }
}

#[test]
fn a_length_coming_in_starts_with_no_room() {
    let laid = spans(&[1.0, 0.0, 1.0], 200.0);
    assert_eq!(laid[1].0, laid[1].1);
    assert!((laid[2].0 - laid[0].1 - GAP).abs() < 1e-3);
}

#[test]
fn the_light_covers_its_length_exactly() {
    let shares = [1.0, 1.0, 1.0, 1.0];
    let laid = spans(&shares, 400.0);
    let light = lit(&shares, 400.0, (2.0, 3.0)).unwrap();
    assert!((light.0 - laid[2].0).abs() < 1e-3);
    assert!((light.1 - laid[2].1).abs() < 1e-3);
}

#[test]
fn nothing_to_lay_out_lights_nothing() {
    assert!(spans(&[], 100.0).is_empty());
    assert!(lit(&[0.0], 100.0, (0.0, 1.0)).is_none());
}
