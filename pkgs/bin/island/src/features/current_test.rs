use serde::Deserialize;

use super::*;

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
struct Settings {
    days: u32,
}

#[test]
fn every_holder_sees_what_is_set() {
    let current = Current::new(Settings { days: 1 });
    let worker = current.clone();
    let before = worker.get();
    let section: toml::Value = toml::from_str("days = 7").unwrap();
    current.set(Some(&section));
    assert_eq!(worker.get().days, 7);
    assert_eq!(before.days, 1, "what was taken stays as it was");
}

#[test]
fn a_section_taken_out_goes_back_to_the_defaults() {
    let current = Current::new(Settings { days: 7 });
    current.set(None);
    assert_eq!(*current.get(), Settings::default());
}
