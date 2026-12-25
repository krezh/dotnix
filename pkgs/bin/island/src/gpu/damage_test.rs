use super::*;
use crate::gpu::renderer::{Covers, NO_CHAIN, NO_CLIP, NO_EDGES, SHAPE};

fn shape(rect: [f32; 4]) -> Sprite {
    Sprite {
        rect,
        uv: [0.0; 4],
        color: [1.0; 4],
        params: [0.0, SHAPE, 2.0, 0.0],
        clip: NO_CLIP,
        edges: NO_EDGES,
        covers: Covers::NONE,
    }
}

fn rect(x: u32, y: u32, w: u32, h: u32) -> Rect<u32> {
    Rect { x, y, w, h }
}

#[test]
fn a_shape_covers_its_rect_in_pixels() {
    let view = View {
        shift: [10.0, 0.0],
        ..View::new([100.0, 50.0])
    };
    let covered = covered(&[shape([20.0, 10.0, 30.0, 20.0])], &view, [200, 100]);
    assert_eq!(covered, Some(rect(58, 18, 64, 44)));
}

#[test]
fn a_clip_trims_what_is_covered() {
    let mut clipped = shape([0.0, 0.0, 100.0, 100.0]);
    clipped.clip = [10.0, 10.0, 20.0, 30.0];
    let covered = covered(&[clipped], &View::new([200.0, 200.0]), [200, 200]);
    assert_eq!(covered, Some(rect(8, 8, 14, 24)));
}

#[test]
fn nothing_drawn_covers_nothing() {
    let view = View::new([100.0, 100.0]);
    assert_eq!(covered(&[], &view, [100, 100]), None);
    let mut hidden = shape([0.0, 0.0, 10.0, 10.0]);
    hidden.clip = [50.0, 50.0, 60.0, 60.0];
    assert_eq!(covered(&[hidden], &view, [100, 100]), None);
}

#[test]
fn coverage_stays_on_the_surface() {
    let covered = covered(
        &[shape([-50.0, -50.0, 500.0, 500.0])],
        &View::new([100.0, 100.0]),
        [100, 100],
    );
    assert_eq!(covered, Some(rect(0, 0, 100, 100)));
}

#[test]
fn the_bar_reaches_its_droplets() {
    let mut bar = shape([100.0, 0.0, 50.0, 30.0]);
    bar.params[1] = MERGED_FILL;
    bar.uv = bar.rect;
    bar.clip = [0.0; 4];
    let mut chain = NO_CHAIN;
    chain[0] = [20.0, 10.0, 0.0, 0.0];
    let view = View {
        chain,
        ..View::new([300.0, 100.0])
    };
    let covered = covered(&[bar], &view, [300, 100]).expect("the bar covers something");
    assert_eq!(covered.x, 16);
    assert_eq!(covered.x + covered.w, 154);
}

#[test]
fn a_turned_sprite_covers_all_it_sweeps() {
    let mut turned = shape([40.0, 45.0, 20.0, 10.0]);
    turned.params[3] = 1.0;
    let covered = covered(&[turned], &View::new([100.0, 100.0]), [100, 100])
        .expect("the sprite covers something");
    assert!(covered.y <= 38 && covered.y + covered.h >= 62);
}

#[test]
fn the_first_frame_is_all_new() {
    let mut damage = Damage::default();
    assert!(damage.next(Some(rect(0, 0, 10, 10)), [100, 100]).is_empty());
}

#[test]
fn a_frame_repaints_what_the_last_covered_and_what_it_covers() {
    let mut damage = Damage::default();
    damage.next(Some(rect(0, 0, 10, 10)), [100, 100]);
    assert_eq!(
        damage.next(Some(rect(20, 0, 10, 10)), [100, 100]),
        vec![rect(0, 0, 10, 10), rect(20, 0, 10, 10)]
    );
    assert_eq!(damage.next(None, [100, 100]), vec![rect(20, 0, 10, 10)]);
}

#[test]
fn an_unmoved_frame_repaints_its_cover_once() {
    let mut damage = Damage::default();
    damage.next(Some(rect(0, 0, 10, 10)), [100, 100]);
    assert_eq!(
        damage.next(Some(rect(0, 0, 10, 10)), [100, 100]),
        vec![rect(0, 0, 10, 10)]
    );
}

#[test]
fn a_resized_surface_is_all_new() {
    let mut damage = Damage::default();
    damage.next(Some(rect(0, 0, 10, 10)), [100, 100]);
    assert!(damage.next(Some(rect(0, 0, 10, 10)), [200, 100]).is_empty());
}
