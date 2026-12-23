use super::{BLUR, DRIFT, FULL, GLASS, MOST_DROPS, NUMBERS, PAPER, SHRINK, Scene, Sheet, WINDOWS};

#[test]
fn every_shader_parses_and_validates() {
    for source in [PAPER, WINDOWS, SHRINK, BLUR, GLASS] {
        let module = naga::front::wgsl::parse_str(&format!("{FULL}{DRIFT}{source}"))
            .unwrap_or_else(|error| panic!("{}", error.emit_to_string(source)));
        let flags = naga::valid::ValidationFlags::all();
        naga::valid::Validator::new(flags, naga::valid::Capabilities::default())
            .validate(&module)
            .expect("the shader validates");
    }
}

#[test]
fn the_glass_is_told_as_much_however_many_drops_there_are() {
    for drops in [0, 1, MOST_DROPS + 1] {
        let scene = Scene {
            papers: &[],
            windows: &[],
            away: 0.0,
            sheet: Sheet {
                body: [0.0; 4],
                drops: vec![[1.0; 4]; drops],
                corner: (0.0, 0.0),
                tint: 0.0,
                color: [0.0; 3],
                present: 1.0,
                blur: 0.0,
                own: 0.0,
                border: (0.0, [0.0; 4]),
                shadow: 0.0,
                splash: None,
            },
            flow: None,
            before: 0.0,
            alone: false,
            scale: 1.0,
        };
        assert_eq!(scene.uniform().len(), NUMBERS);
    }
}
