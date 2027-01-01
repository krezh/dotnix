use crate::features::check_settings;

fn checked(raw: &str) -> Result<(), String> {
    check_settings("notifications", &toml::from_str(raw).unwrap())
}

#[test]
fn the_chime_takes_a_known_sound_and_a_percentage() {
    assert!(checked("[chime]\nsound = \"glass\"\nvolume = 60").is_ok());
    assert!(checked("[chime]\nsound = \"off\"").is_ok());
    assert!(checked("[chime]\nsound = \"gong\"").is_err());
    assert!(checked("[chime]\nvolume = 101").is_err());
}

#[test]
fn a_pop_up_shows_for_at_least_a_second() {
    assert!(checked("timeout_seconds = 8").is_ok());
    assert!(checked("timeout_seconds = 0").is_err());
}
