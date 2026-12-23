use super::*;

fn at(x: f32, y: f32) -> Sprite {
    Sprite::shape([x, y, 10.0, 10.0], [1.0; 4], 0.0, 2.0)
}

#[test]
fn a_pull_moves_only_what_is_in_the_area() {
    let mut sprites = [at(20.0, 20.0), at(20.0, 200.0), at(200.0, 20.0)];
    pulled_along(&mut sprites, [0.0, 0.0, 100.0, 100.0], 12.0);
    assert_eq!(sprites[0].rect[1], 32.0);
    assert_eq!(sprites[1].rect[1], 200.0);
    assert_eq!(sprites[2].rect[1], 20.0);
}

#[test]
fn a_pull_up_takes_things_the_other_way() {
    let mut sprites = [at(20.0, 20.0)];
    pulled_along(&mut sprites, [0.0, 0.0, 100.0, 100.0], -12.0);
    assert_eq!(sprites[0].rect[1], 8.0);
}

#[test]
fn a_card_and_what_opens_a_list_in_it_never_share_an_anchor() {
    let id = "calendar-reminder";
    let names = [
        frame_anchor(id),
        opener_anchor(id),
        GROW_SHEET.into(),
        GROW_COMING.into(),
        GROW_LEAVING.into(),
    ];
    for (at, name) in names.iter().enumerate() {
        assert!(!names[at + 1..].contains(name), "{name} is shared");
    }
    for grow in [GROW_SHEET, GROW_COMING, GROW_LEAVING] {
        assert_ne!(frame_anchor(grow), SharedString::from(grow));
        assert_ne!(opener_anchor(grow), SharedString::from(grow));
    }
}

#[test]
fn a_gliding_edge_moves_only_its_own_side() {
    let edge = |right: bool, value: f32| Ease {
        key: 0,
        from: 0,
        to: 1,
        easing: Easing::Edge { right },
        value,
        config: crate::stage::SHAPE_SPRING,
        follows: None,
    };
    let mut pill = [Sprite::shape([100.0, 0.0, 40.0, 30.0], [1.0; 4], 8.0, 2.0)];
    ease_sprites(&edge(false, 100.0), 70.0, 1.0, &mut pill);
    assert_eq!(pill[0].rect, [70.0, 0.0, 70.0, 30.0]);
    ease_sprites(&edge(true, 140.0), 120.0, 1.0, &mut pill);
    assert_eq!(pill[0].rect, [70.0, 0.0, 50.0, 30.0]);
}
