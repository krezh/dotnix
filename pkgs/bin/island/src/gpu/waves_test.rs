use super::{CLEARED, LAYERS, LIT, Layer, NUMBERS, WAVES, WavesLook};
use crate::gpu::{Drift, backdrop::FULL, drift::DRIFT};

#[test]
fn the_shaders_validate_and_the_uniform_fills_them() {
    for fragment in [LIT, CLEARED] {
        let source = format!("{FULL}{DRIFT}{WAVES}{fragment}");
        let module = naga::front::wgsl::parse_str(&source)
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&source)));
        let flags = naga::valid::ValidationFlags::all();
        naga::valid::Validator::new(flags, naga::valid::Capabilities::default())
            .validate(&module)
            .expect("the shader validates");
    }
    let look = WavesLook {
        scene: [0.0; 4],
        layers: [Layer::default(); LAYERS],
        down: 0.0,
        soft: 0.0,
        shown: 0.0,
        drift: Drift::default(),
    };
    assert_eq!(look.uniform().len(), NUMBERS);
}
