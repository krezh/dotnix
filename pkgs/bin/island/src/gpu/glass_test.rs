use std::time::Instant;

use super::*;

const RECT: [f32; 4] = [10.0, 20.0, 100.0, 40.0];

fn shape() -> Sprite {
    Sprite::shape(RECT, [0.0; 4], 8.0, 2.0)
}

fn frame(
    glass: &mut Glass<u8>,
    pointer: Option<(f32, f32)>,
    over: bool,
    held: bool,
) -> Option<Sprite> {
    glass.begin(pointer);
    let lit = glass.lit(1, None, shape(), over, held);
    glass.finish();
    lit
}

fn run(glass: &mut Glass<u8>, seconds: f32) {
    let now = Instant::now();
    for _ in 0..(seconds * 120.0) as usize {
        glass.advance(1.0 / 120.0, now);
    }
}

#[test]
fn nothing_shows_where_the_pointer_has_not_been() {
    let mut glass = Glass::default();
    assert!(frame(&mut glass, Some((0.0, 0.0)), false, false).is_none());
    assert!(glass.is_settled());
}

#[test]
fn comes_in_under_the_pointer_lit_where_it_is() {
    let mut glass = Glass::default();
    frame(&mut glass, Some((40.0, 30.0)), true, false);
    assert!(!glass.is_settled());
    run(&mut glass, 1.0);
    let lit = frame(&mut glass, Some((40.0, 30.0)), true, false).expect("shown");
    assert_eq!(lit.rect, RECT);
    assert_eq!(lit.params[0], 8.0);
    assert!((lit.color[3] - 1.0).abs() < 0.01);
    assert!((lit.uv[0] - 30.0).abs() < 0.01 && (lit.uv[1] - 10.0).abs() < 0.01);
}

#[test]
fn its_light_follows_the_pointer() {
    let mut glass = Glass::default();
    frame(&mut glass, Some((20.0, 30.0)), true, false);
    run(&mut glass, 1.0);
    frame(&mut glass, Some((100.0, 30.0)), true, false);
    run(&mut glass, 0.02);
    let moving = frame(&mut glass, Some((100.0, 30.0)), true, false).expect("shown");
    assert!(moving.uv[0] > 10.0 && moving.uv[0] < 90.0);
    run(&mut glass, 1.0);
    let rested = frame(&mut glass, Some((100.0, 30.0)), true, false).expect("shown");
    assert!((rested.uv[0] - 90.0).abs() < 0.2);
}

#[test]
fn fades_out_after_the_pointer_and_is_let_go() {
    let mut glass = Glass::default();
    frame(&mut glass, Some((40.0, 30.0)), true, false);
    run(&mut glass, 1.0);
    frame(&mut glass, Some((400.0, 30.0)), false, false);
    run(&mut glass, 0.01);
    let leaving = frame(&mut glass, Some((400.0, 30.0)), false, false).expect("still fading");
    assert!(leaving.color[3] < 1.0 && leaving.color[3] > 0.0);
    run(&mut glass, 1.0);
    assert!(frame(&mut glass, Some((400.0, 30.0)), false, false).is_none());
    assert!(glass.panes.is_empty());
}

#[test]
fn gives_under_a_press_and_comes_back() {
    let mut glass = Glass::default();
    frame(&mut glass, Some((40.0, 30.0)), true, false);
    run(&mut glass, 1.0);
    frame(&mut glass, Some((40.0, 30.0)), true, true);
    run(&mut glass, 1.0);
    let held = frame(&mut glass, Some((40.0, 30.0)), true, true).expect("shown");
    let inset = PRESS_INSET;
    assert!((held.rect[0] - (RECT[0] + inset)).abs() < 0.01);
    assert!((held.rect[2] - (RECT[2] - 2.0 * inset)).abs() < 0.01);
    assert!((held.uv[2] - 1.0).abs() < 0.01);
    frame(&mut glass, Some((40.0, 30.0)), true, false);
    run(&mut glass, 1.0);
    let let_go = frame(&mut glass, Some((40.0, 30.0)), true, false).expect("shown");
    assert_eq!(let_go.rect, RECT);
}

#[test]
fn what_is_no_longer_drawn_is_dropped() {
    let mut glass = Glass::default();
    frame(&mut glass, Some((40.0, 30.0)), true, false);
    glass.begin(None);
    glass.finish();
    assert!(glass.panes.is_empty());
}

const LIST: u8 = 9;
const ROW_A: [f32; 4] = [10.0, 0.0, 100.0, 30.0];
const ROW_B: [f32; 4] = [10.0, 100.0, 100.0, 30.0];

fn row(rect: [f32; 4]) -> Sprite {
    Sprite::shape(rect, [0.0; 4], 8.0, 2.0)
}

/// A frame over the two rows, the pointer on `over` of them; what each drew.
fn rows(glass: &mut Glass<u8>, over: Option<u8>) -> [Option<Sprite>; 2] {
    let pointer = over.map(|key| {
        if key == 1 {
            (40.0, 15.0)
        } else {
            (40.0, 115.0)
        }
    });
    glass.begin(pointer);
    let a = glass.lit(1, Some(LIST), row(ROW_A), over == Some(1), false);
    let b = glass.lit(2, Some(LIST), row(ROW_B), over == Some(2), false);
    glass.finish();
    [a, b]
}

#[test]
fn along_a_list_one_glass_slides_to_what_the_pointer_is_on() {
    let mut glass = Glass::default();
    rows(&mut glass, Some(1));
    run(&mut glass, 1.0);
    let [a, b] = rows(&mut glass, Some(1));
    assert_eq!(a.expect("on the first row").rect, ROW_A);
    assert!(b.is_none());
    rows(&mut glass, Some(2));
    run(&mut glass, 0.05);
    let [a, b] = rows(&mut glass, Some(2));
    assert!(a.is_none());
    let sliding = b.expect("drawn with the row it is going to");
    assert!(sliding.rect[1] > ROW_A[1] && sliding.rect[1] < ROW_B[1]);
    assert!(
        sliding.rect[3] > ROW_A[3],
        "its leading edge runs ahead of its trailing one"
    );
    run(&mut glass, 1.5);
    let [_, b] = rows(&mut glass, Some(2));
    let rested = b.expect("on the second row").rect;
    for (got, want) in rested.iter().zip(ROW_B) {
        assert!((got - want).abs() < 0.2);
    }
}

#[test]
fn along_a_list_it_grows_in_and_goes_out_where_it_was() {
    let mut glass = Glass::default();
    let [a, _] = rows(&mut glass, Some(1));
    assert!(a.is_none(), "nothing until it starts coming in");
    run(&mut glass, 0.02);
    let [a, _] = rows(&mut glass, Some(1));
    let growing = a.expect("coming in").rect;
    assert!(growing[2] < ROW_A[2] && growing[2] >= ROW_A[2] * GROWN_FROM - 0.01);
    run(&mut glass, 1.0);
    rows(&mut glass, None);
    run(&mut glass, 0.01);
    let [a, b] = rows(&mut glass, None);
    assert!(a.expect("fading where it was").color[3] < 1.0);
    assert!(b.is_none());
    run(&mut glass, 1.0);
    rows(&mut glass, None);
    assert!(glass.lists.is_empty());
}

#[test]
fn glazed_glass_always_shows_its_light_resting_in_the_middle() {
    let mut glass = Glass::default();
    glass.begin(None);
    let lit = glass.glazed(1, shape(), false, Tone::Chosen);
    glass.finish();
    assert_eq!(lit.color[3], 1.0);
    assert_eq!(lit.uv[3], 1.0, "drawn as what is chosen");
    assert_eq!(lit.uv[0], RECT[2] / 2.0);
    assert_eq!(lit.uv[1], RECT[3] / 2.0);
    assert!(glass.is_settled());
}

#[test]
fn on_a_row_that_moves_the_glass_moves_with_it() {
    let mut glass = Glass::default();
    rows(&mut glass, Some(1));
    run(&mut glass, 1.0);
    let moved = [ROW_A[0] + 12.0, ROW_A[1], ROW_A[2], ROW_A[3]];
    glass.begin(Some((ROW_A[0] + 20.0, ROW_A[1] + 5.0)));
    let lit = glass.lit(1, Some(LIST), row(moved), true, false);
    glass.finish();
    assert_eq!(lit.expect("still on the row").rect, moved);
}
