use super::span;

#[test]
fn screens_side_by_side_share_one_scene() {
    let left = ((0, 0), (2560.0, 1440.0));
    let right = ((2560, 100), (1920.0, 1080.0));
    let all = || [left, right].into_iter();
    assert_eq!(span(all(), left, 1.0), [0.0, 0.0, 4480.0, 1440.0]);
    assert_eq!(span(all(), right, 2.0), [5120.0, 200.0, 8960.0, 2880.0]);
}

#[test]
fn one_screen_is_the_whole_scene_wherever_it_is() {
    let only = ((2560, 100), (1920.0, 1080.0));
    assert_eq!(
        span(std::iter::empty(), only, 1.0),
        [0.0, 0.0, 1920.0, 1080.0]
    );
    let unknown = ((0, 0), (0.0, 0.0));
    assert_eq!(
        span([unknown].into_iter(), only, 1.0),
        [0.0, 0.0, 1920.0, 1080.0]
    );
}
