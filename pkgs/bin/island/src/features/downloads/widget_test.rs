use super::*;

fn overall(running: bool, done: u64, total: u64) -> Overall {
    Overall {
        running,
        done,
        total,
        ..Overall::default()
    }
}

fn colors(drawing: &Drawing) -> Vec<[f32; 4]> {
    drawing
        .shapes
        .iter()
        .map(|shape| match shape {
            Shape::Stroke { color, .. } => *color,
            _ => panic!("the ring is drawn in strokes"),
        })
        .collect()
}

#[test]
fn the_ring_fills_over_its_track_and_greys_while_paused() {
    assert_eq!(
        colors(&ring(&overall(true, 1, 2))),
        [color(SURFACE1), color(ACCENT)]
    );
    assert_eq!(
        colors(&ring(&overall(false, 1, 2))),
        [color(SURFACE1), color(OVERLAY1)]
    );
}

#[test]
fn only_the_track_shows_while_nothing_is_known() {
    assert_eq!(colors(&ring(&overall(true, 0, 0))), [color(SURFACE1)]);
    assert_eq!(colors(&ring(&overall(true, 0, 9))), [color(SURFACE1)]);
}
