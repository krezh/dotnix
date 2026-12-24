use super::{SHADER, Sprite};

#[test]
fn the_shader_parses_and_validates() {
    let module = naga::front::wgsl::parse_str(SHADER).expect("the shader parses");
    let flags = naga::valid::ValidationFlags::all();
    naga::valid::Validator::new(flags, naga::valid::Capabilities::default())
        .validate(&module)
        .expect("the shader validates");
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
