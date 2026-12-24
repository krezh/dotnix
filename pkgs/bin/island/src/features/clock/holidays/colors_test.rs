use super::*;

#[test]
fn every_name_has_a_color() {
    for name in NAMES {
        assert!(color(name).is_some(), "{name}");
        assert_eq!(named(name), Some(name));
    }
    for name in palette::NAMES {
        assert!(named(name).is_some(), "{name}");
    }
    assert_eq!(color("beige"), None);
}

#[test]
fn red_is_never_taken_unasked() {
    let taken: Vec<&str> = (0..NAMES.len()).map(nth).collect();
    assert!(!taken.contains(&"red"));
    assert_eq!(taken[0], "peach");
    assert_eq!(taken[1], "sapphire");
}
