use std::collections::BTreeMap;

use super::*;

#[test]
fn an_invalid_or_failed_raise_is_not_kept() {
    let hub = Hub::default();
    hub.begin("info", Home::Config);
    let malformed = Spec::from_wire(&BTreeMap::from([(
        "audio::[".to_owned(),
        "debug".to_owned(),
    )]));
    hub.raise(1, malformed);
    assert!(lock(&hub.raised).is_empty());

    let valid = Spec::from_wire(&BTreeMap::from([("audio".to_owned(), "debug".to_owned())]));
    hub.raise(2, valid);
    assert!(lock(&hub.raised).is_empty());
}

#[test]
fn a_failed_set_leaves_the_previous_level() {
    let hub = Hub::default();
    hub.begin("info", Home::Config);
    assert!(hub.set("audio::[=debug").is_err());
    assert_eq!(hub.levels().now, "info");
    assert!(hub.set("").is_err());
    assert_eq!(hub.levels().now, "info");
    assert!(hub.set("debug").is_err());
    assert_eq!(hub.levels().now, "info");
}
