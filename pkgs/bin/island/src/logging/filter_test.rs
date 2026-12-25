use super::*;

#[test]
fn a_bare_level_is_island_s_and_a_named_one_its_module_s() {
    let spec = Spec::parse("debug,audio=trace").unwrap();
    assert_eq!(spec.at("island::launch"), LevelFilter::DEBUG);
    assert_eq!(
        spec.at("island::features::audio::pulse"),
        LevelFilter::TRACE
    );
    assert_eq!(spec.at("wgpu_core::device"), LevelFilter::WARN);
    assert!(Spec::parse("audio=loud").is_err());
    assert!(spec.filter().is_ok());
}

#[test]
fn a_path_inside_a_feature_is_reached_by_its_short_name() {
    let spec = Spec::parse("audio::pulse=debug").unwrap();
    assert_eq!(
        spec.at("island::features::audio::pulse"),
        LevelFilter::DEBUG
    );
    assert_eq!(spec.at("island::features::audio::view"), LevelFilter::INFO);
}

#[test]
fn raising_one_module_leaves_the_rest_and_never_lowers() {
    let spec = Spec::parse("audio=trace,tray::sni=error").unwrap();
    let mut audio = Spec::default();
    audio.set("audio", LevelFilter::DEBUG);
    let mut tray = Spec::default();
    tray.set("tray", LevelFilter::DEBUG);
    let raised = spec.raised([&audio, &tray]);
    assert_eq!(raised.at("island::features::audio"), LevelFilter::TRACE);
    assert_eq!(raised.at("island::features::tray::sni"), LevelFilter::DEBUG);
    assert_eq!(raised.at("island::launch"), LevelFilter::INFO);
    assert_eq!(raised.at("zbus"), LevelFilter::WARN);
}

#[test]
fn what_other_programs_are_told_reads_back_the_same() {
    let spec = Spec::parse("lock=debug,tray::sni=error,wgpu=off").unwrap();
    assert_eq!(Spec::exactly(&spec.levels()), Some(spec));
    assert_eq!(Spec::exactly(&BTreeMap::new()), None);
    let wrong = BTreeMap::from([("island".to_owned(), "loud".to_owned())]);
    assert_eq!(Spec::exactly(&wrong), None);
}

#[test]
fn hyphenated_feature_names_match_their_module() {
    for text in ["which-key=debug", "which_key=debug"] {
        let spec = Spec::parse(text).unwrap();
        assert_eq!(
            spec.at("island::features::which_key::panel"),
            LevelFilter::DEBUG
        );
        assert!(spec.filter().is_ok());
    }
}
