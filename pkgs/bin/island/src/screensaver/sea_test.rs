use std::time::Duration;

use super::Sea;

const SCENE: [f32; 4] = [0.0, 0.0, 2560.0, 1440.0];

#[test]
fn one_seed_is_one_sea() {
    let hour = Duration::from_secs(3600);
    assert_eq!(Sea::new(7).at(hour, SCENE), Sea::new(7).at(hour, SCENE));
    assert_ne!(Sea::new(7), Sea::new(8));
}

#[test]
fn it_barely_moves_from_one_frame_to_the_next_even_after_days() {
    let sea = Sea::new(3);
    let days = Duration::from_secs(400_000);
    let now = sea.at(days, SCENE).layers;
    let then = sea.at(days + Duration::from_millis(16), SCENE).layers;
    for (now, then) in now.iter().zip(then) {
        assert!((now.y - then.y).abs() < 1.0);
        for (now, then) in now.along.iter().zip(then.along) {
            let moved = (now - then).abs();
            assert!(moved > 0.001 && moved < 0.02 || moved > 6.2, "{moved}");
        }
    }
}

#[test]
fn a_bigger_scene_shows_the_same_sea_bigger() {
    let sea = Sea::new(3);
    let small = sea.at(Duration::ZERO, [0.0, 0.0, 1920.0, 1080.0]).layers[0];
    let big = sea.at(Duration::ZERO, [0.0, 0.0, 3840.0, 2160.0]).layers[0];
    assert!((big.y - 2.0 * small.y).abs() < 0.01);
    assert!((big.turns[0] * 2.0 - small.turns[0]).abs() < 1e-6);
}
