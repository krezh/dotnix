use std::time::Instant;

use super::{Exit, Turns};

const FRAME: f32 = 1.0 / 120.0;

#[test]
fn cards_leave_by_the_right_then_the_left_in_turn() {
    let mut turns = Turns::default();
    let start = Instant::now();
    let ways: Vec<f32> = (0..4)
        .map(|_| {
            let mut exit = Exit::new(500.0);
            exit.slide(&mut turns, start);
            for _ in 0..10 {
                exit.advance(FRAME, Instant::now());
            }
            exit.offset().signum()
        })
        .collect();
    assert_eq!(ways, [1.0, -1.0, 1.0, -1.0]);
}

#[test]
fn its_room_waits_until_it_is_clear_then_closes_without_a_jump() {
    let mut exit = Exit::new(500.0);
    exit.slide(&mut Turns::default(), Instant::now());
    let mut room = exit.room();
    for _ in 0..240 {
        exit.advance(FRAME, Instant::now());
        if exit.out() < 0.6 {
            assert_eq!(exit.room(), 1.0, "its room waits for it");
        }
        assert!(
            room - exit.room() < 0.1,
            "from {room} to {} in a frame",
            exit.room()
        );
        room = exit.room();
    }
    assert!(exit.is_done());
}
