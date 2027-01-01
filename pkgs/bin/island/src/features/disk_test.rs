use super::{Low, Settings, judge};
use crate::features::check_settings;

#[test]
fn settings_are_checked() {
    assert!(Settings::default().paths.is_empty());
    let check = |raw: &str| check_settings("disk", &toml::from_str(raw).unwrap());
    assert_eq!(check("paths = ['/']\nlow_gib = 5"), Ok(()));
    assert!(check("low = 5").is_err());
}

const LOW: u64 = 10_000;

fn disks(free: &[(&str, u64)]) -> Vec<(String, u64)> {
    free.iter()
        .map(|(mount, free)| ((*mount).to_owned(), *free))
        .collect()
}

fn low(mount: &str, free: u64) -> Option<Low> {
    Some(Low {
        mount: mount.to_owned(),
        free,
    })
}

#[test]
fn nothing_shows_with_room_on_every_disk() {
    assert_eq!(
        judge(&disks(&[("/", 50_000), ("/nix", 20_000)]), LOW, None),
        (None, None)
    );
}

#[test]
fn the_fullest_low_disk_shows() {
    let readings = disks(&[("/", 9_000), ("/nix", 3_000), ("/home", 40_000)]);
    assert_eq!(judge(&readings, LOW, None), (low("/nix", 3_000), None));
}

#[test]
fn a_snooze_holds_until_half_as_much_is_free() {
    let snoozed = Some(6_000);
    assert_eq!(
        judge(&disks(&[("/", 4_000)]), LOW, snoozed),
        (None, snoozed)
    );
    assert_eq!(
        judge(&disks(&[("/", 3_001)]), LOW, snoozed),
        (None, snoozed)
    );
    assert_eq!(
        judge(&disks(&[("/", 3_000)]), LOW, snoozed),
        (low("/", 3_000), None)
    );
}

#[test]
fn a_snooze_ends_once_no_disk_is_low() {
    assert_eq!(
        judge(&disks(&[("/", 12_000)]), LOW, Some(6_000)),
        (None, None)
    );
}
