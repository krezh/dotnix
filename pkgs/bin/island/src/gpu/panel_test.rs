use super::*;
use std::rc::Rc;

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

#[test]
fn an_edge_gliding_down_moves_only_its_own_side() {
    let edge = |bottom: bool, value: f32| Ease {
        key: 0,
        from: 0,
        to: 1,
        easing: Easing::Down { bottom },
        value,
        config: crate::stage::SHAPE_SPRING,
        follows: None,
    };
    let mut row = [Sprite::shape([8.0, 100.0, 40.0, 30.0], [1.0; 4], 8.0, 2.0)];
    ease_sprites(&edge(false, 100.0), 70.0, 1.0, &mut row);
    assert_eq!(row[0].rect, [8.0, 70.0, 40.0, 60.0]);
    ease_sprites(&edge(true, 130.0), 110.0, 1.0, &mut row);
    assert_eq!(row[0].rect, [8.0, 70.0, 40.0, 40.0]);
}

#[test]
fn an_open_popover_covers_the_tracks_under_it() {
    let track = |key, from| Sliding {
        key,
        rect: [0.0, 0.0, 100.0, 16.0],
        seen: [0.0, 0.0, 100.0, 16.0],
        on_change: Rc::new(|_, _| {}),
        fill: None,
        from,
        to: from + 1,
    };
    let mut built = Built {
        sliding: vec![track(1, 0)],
        above: Some(5),
        ..Built::default()
    };
    let at = |built: &Built| built.track_at((50.0, 8.0)).map(|track| track.key);
    assert_eq!(at(&built), Some(1));
    built.hits.push(Hit {
        rect: [0.0, 0.0, 200.0, 200.0],
        blocks: true,
        ..Hit::default()
    });
    assert_eq!(at(&built), None);
    built.sliding.insert(0, track(2, 6));
    assert_eq!(at(&built), Some(2));
}

#[test]
fn a_collapsed_field_is_cramped_when_open_it_would_cover_what_is_beside_it() {
    let chip = [300.0, 0.0, 28.0, 28.0];
    let beside = |right: f32| Some([0.0, 0.0, right, 28.0]);
    assert!(!is_cramped(chip, beside(100.0), 220.0));
    assert!(!is_cramped(chip, beside(101.0), 219.0));
    assert!(is_cramped(chip, beside(101.0), 220.0));
    assert!(is_cramped(chip, None, 220.0));
}

#[test]
fn a_field_popping_out_grows_whole_and_uncovers_what_it_holds() {
    let bounds = [50.0, 0.0, 300.0, 36.0];
    let shape = |x, w| Sprite::shape([x, 4.0, w, 28.0], [1.0; 4], 10.0, 2.0);
    let fill = fielded(shape(100.0, 200.0), (100.0, 200.0), (150.0, 30.0), bounds);
    assert_eq!(fill.rect, [150.0, 4.0, 150.0, 28.0]);
    let words = fielded(shape(130.0, 60.0), (100.0, 200.0), (150.0, 30.0), bounds);
    assert_eq!(words.rect, [130.0, 4.0, 60.0, 28.0]);
    assert_eq!(
        words.clip,
        shape(130.0, 60.0).within([180.0, 0.0, 300.0, 36.0]).clip
    );
}

fn list(reach: f32) -> Scrolling {
    Scrolling {
        key: "list".into(),
        rect: [0.0, 0.0, 100.0, 100.0],
        reach,
        follows: false,
        from: 0,
        to: 1,
        parent: None,
        painted: 0.0,
        start: 0.0,
        most: reach,
        fixed: false,
        clip: [0.0, 0.0, 100.0, 100.0],
        soft: Some(reach),
        spill: 0.0,
        redraws_after: f32::INFINITY,
        rebuilds: false,
        moved: 0.0,
        carried: 0.0,
        seen: [0.0, 0.0, 100.0, 100.0],
    }
}

#[test]
fn a_list_that_left_some_out_is_laid_out_again_before_they_come_into_view() {
    let outscrolled = |redraws_after: f32, offset: f32| {
        let built = Built {
            scrolling: vec![Scrolling {
                painted: 300.0,
                redraws_after,
                ..list(1000.0)
            }],
            ..Built::default()
        };
        built.outscrolled(&"list".into(), &HashMap::from([("list".into(), offset)]))
    };
    assert!(!outscrolled(120.0, 400.0));
    assert!(outscrolled(120.0, 430.0));
    assert!(outscrolled(120.0, 170.0));
    assert!(!outscrolled(f32::INFINITY, 1000.0));
}

#[test]
fn a_shadow_spills_past_an_edge_until_more_lies_that_way() {
    let scrolled = |reach: f32, offset: f32| {
        let mut built = Built {
            sprites: vec![at(20.0, 20.0)],
            scrolling: vec![Scrolling {
                spill: 24.0,
                ..list(reach)
            }],
            ..Built::default()
        };
        let offsets = HashMap::from([("list".into(), offset)]);
        built.rescroll(&offsets);
        let mut own = built.sprites.clone();
        built.scroll_sprites(&offsets, &mut own);
        assert_eq!(built.scrolling[0].seen, [0.0, 0.0, 100.0, 100.0]);
        own[0].clip
    };
    assert_eq!(scrolled(0.0, 0.0), [-24.0, -24.0, 124.0, 124.0]);
    assert_eq!(scrolled(200.0, 0.0), [-24.0, -24.0, 124.0, 100.0]);
    assert_eq!(scrolled(200.0, 200.0), [-24.0, 0.0, 124.0, 124.0]);
}
