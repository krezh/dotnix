use super::without;

fn area(rects: &[[f32; 4]]) -> f32 {
    rects.iter().map(|[_, _, w, h]| w * h).sum()
}

#[test]
fn a_hole_leaves_everything_round_it() {
    let left = without(vec![[0.0, 0.0, 100.0, 20.0]], [40.0, 5.0, 10.0, 10.0]);
    assert_eq!(left.len(), 4);
    assert_eq!(area(&left), 2000.0 - 100.0);
}

#[test]
fn a_hole_over_an_edge_takes_only_what_it_covers() {
    let left = without(vec![[0.0, 0.0, 100.0, 20.0]], [90.0, -5.0, 30.0, 30.0]);
    assert_eq!(left, [[0.0, 0.0, 90.0, 20.0]]);
}

#[test]
fn a_hole_elsewhere_takes_nothing() {
    let whole = vec![[0.0, 0.0, 100.0, 20.0]];
    assert_eq!(without(whole.clone(), [200.0, 0.0, 5.0, 5.0]), whole);
}
