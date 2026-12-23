use super::{Phase, Shown, draw};

const SIZE: (u32, u32) = (640, 360);

fn shown(phase: Phase, dots: usize) -> Vec<u8> {
    let shown = Shown {
        phase,
        dots,
        says: None,
    };
    draw(SIZE, &shown, &mut None).unwrap().data().to_vec()
}

#[test]
fn nothing_shows_through() {
    let pixels = shown(Phase::Locked, 3);
    assert!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 255)
    );
}

#[test]
fn what_is_typed_and_what_comes_of_it_can_be_told_apart() {
    let empty = shown(Phase::Locked, 0);
    assert_ne!(empty, shown(Phase::Locked, 1));
    assert_ne!(empty, shown(Phase::Checking, 0));
    assert_ne!(empty, shown(Phase::Refused, 0));
}

#[test]
fn words_are_done_without_where_there_are_no_letters() {
    let words = Shown {
        phase: Phase::Locked,
        dots: 0,
        says: Some("Enter password".to_owned()),
    };
    assert!(draw(SIZE, &words, &mut None).is_some());
}
