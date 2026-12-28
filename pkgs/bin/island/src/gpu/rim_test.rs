use super::{
    GAP, MAX_BOTTOM_SEGMENT, MAX_TOP_OPEN_SEGMENT, MAX_TOP_SEGMENT, lit, spans, track_width,
};
use crate::rim::Edge;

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

#[test]
fn few_workspaces_cap_each_segment_instead_of_spanning_the_bar() {
    let width = track_width(Edge::Bottom, &[1.0, 1.0], 516.0, 19.0, 1.0);
    assert!((width - (2.0 * MAX_BOTTOM_SEGMENT + GAP)).abs() < 1e-3);
}

#[test]
fn many_workspaces_stay_within_the_centered_share_of_the_bar() {
    let width = track_width(Edge::Bottom, &[1.0; 12], 516.0, 19.0, 1.0);
    assert!(width < 516.0 * 0.43);
}

#[test]
fn opening_a_special_workspace_widens_its_top_dash() {
    let closed = track_width(Edge::Top, &[1.0], 516.0, 19.0, 0.0);
    let open = track_width(Edge::Top, &[1.0], 516.0, 19.0, 1.0);
    assert!((closed - MAX_TOP_SEGMENT).abs() < 1e-3);
    assert!((open - MAX_TOP_OPEN_SEGMENT).abs() < 1e-3);
}
