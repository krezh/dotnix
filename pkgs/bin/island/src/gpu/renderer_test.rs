use super::{Covers, SHADER, Sprite};

#[test]
fn the_shader_parses_and_validates() {
    let module = naga::front::wgsl::parse_str(SHADER).expect("the shader parses");
    let flags = naga::valid::ValidationFlags::all();
    naga::valid::Validator::new(flags, naga::valid::Capabilities::default())
        .validate(&module)
        .expect("the shader validates");
}

#[test]
fn what_lies_over_a_sprite_has_a_cards_corners_and_moves_with_it() {
    let radius = format!("COVER_RADIUS: f32 = {:.1}", crate::ui::PANEL_RADIUS);
    assert!(SHADER.contains(&radius));
    let covers = Covers {
        rects: [[1.0, 2.0, 30.0, 40.0], [0.0; 4]],
        by: [1.0, 0.0, 0.0, 0.0],
    };
    let moved = Sprite::shape([0.0, 0.0, 10.0, 10.0], [1.0; 4], 2.0, 2.0)
        .under(covers)
        .moved(5.0, 6.0);
    assert_eq!(moved.covers.rects[0], [6.0, 8.0, 30.0, 40.0]);
}

#[test]
fn a_ring_fades_down_without_changing_its_width() {
    let ring = Sprite::ring([0.0, 0.0, 10.0, 10.0], [1.0; 4], 2.0, 2.0).fading_down(0.5);
    assert_eq!(ring.uv, [0.0, 0.5, 0.0, 0.0]);
    let shape = Sprite::shape([0.0, 0.0, 10.0, 10.0], [1.0; 4], 2.0, 2.0).fading_down(0.5);
    assert_eq!(shape.uv, [0.5, 0.0, 0.0, 0.0]);
}

#[test]
fn an_image_at_rest_is_only_moved() {
    let icon = Sprite::image([3.5, 2.0, 16.0, 16.0], [0.0; 4], [1.0; 4]);
    let still = icon.glided((10.0, 5.0), (0.0, 0.0), 1.0);
    assert_eq!(still.rect, icon.moved(10.0, 5.0).rect);
    assert_eq!(still.params, icon.params);
}

#[test]
fn an_image_glides_between_pixels_toward_the_one_it_rests_on() {
    let icon = Sprite::image([3.5, 2.0, 16.0, 16.0], [0.0; 4], [1.0; 4]);
    for off in [0.7, 0.3, 0.01] {
        let sprite = icon.glided((10.0, 5.0), (0.0, off), 1.0);
        assert!(sprite.is_image());
        assert_eq!(sprite.rect[0], 13.0);
        assert!((sprite.rect[1] - 7.0 - off).abs() < 0.0001);
    }
}
