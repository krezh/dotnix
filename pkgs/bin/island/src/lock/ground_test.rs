use super::Ground;

#[test]
fn a_bigger_screen_of_the_same_shape_is_the_same_picture() {
    let ground = Ground::new((2560.0, 1440.0));
    assert_eq!(ground.k, 1.6);
    assert_eq!(ground.middle(800.0, 304.0), (1280.0, 486.4));
    assert_eq!(ground.top_right(1600.0, 0.0), (2560.0, 0.0));
}

#[test]
fn corners_stay_corners_on_a_wide_screen() {
    let ground = Ground::new((3440.0, 1440.0));
    assert_eq!(ground.k, 1.6);
    let (x, y) = ground.bottom_right(1556.0, 852.0);
    assert!((x - (3440.0 - 44.0 * 1.6)).abs() < 0.01);
    assert!((y - (1440.0 - 48.0 * 1.6)).abs() < 0.01);
}
