use molt_core::build::present::StepState;

use super::{RING, reached, ring};
use crate::drawing::Shape;

fn steps() -> Vec<(StepState, f32)> {
    vec![
        (StepState::Done, 1.0),
        (StepState::Done, 1.0),
        (StepState::Now, 0.5),
        (StepState::Waiting, 0.0),
    ]
}

#[test]
fn the_ring_has_an_arc_a_step_and_a_track_under_the_one_filling() {
    let drawing = ring(&steps());
    assert_eq!(drawing.side, RING);
    // Two done, the one under way over its track, and one waiting.
    assert_eq!(drawing.shapes.len(), 5);
    for shape in &drawing.shapes {
        let Shape::Stroke { points, .. } = shape else {
            panic!("the ring is drawn in strokes");
        };
        assert!(
            points
                .iter()
                .all(|(x, y)| (0.0..=RING).contains(x) && (0.0..=RING).contains(y))
        );
    }
}

#[test]
fn only_a_new_step_or_a_failure_is_news() {
    let mut later = steps();
    later[2].1 = 0.9;
    assert_eq!(reached(&steps()), reached(&later));
    later[2] = (StepState::Done, 1.0);
    assert_ne!(reached(&steps()), reached(&later));
    later[3] = (StepState::Failed, 1.0);
    assert_eq!(reached(&later), (3, true));
}
