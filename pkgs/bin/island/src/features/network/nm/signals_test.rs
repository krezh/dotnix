use std::collections::HashMap;

use zbus::{OwnedVariant as OwnedValue, Variant as Value};

use super::super::bus::DEVICE;
use super::{ACCESS_POINT, CONNECTION, Properties, SETTINGS, Seen, saved_changed, seen};

fn changed(values: &[(&str, Value<'static>)]) -> Properties {
    values
        .iter()
        .map(|(name, value)| {
            (
                (*name).to_owned(),
                OwnedValue::try_from(value.clone()).unwrap(),
            )
        })
        .collect::<HashMap<_, _>>()
}

#[test]
fn only_strength_and_last_seen_are_followed_quietly() {
    let strength = changed(&[("Strength", Value::U8(62)), ("LastSeen", Value::I32(9))]);
    assert_eq!(seen(ACCESS_POINT, &strength, &[]), Some(Seen::Strength(62)));
    let last_seen = changed(&[("LastSeen", Value::I32(9))]);
    assert_eq!(seen(ACCESS_POINT, &last_seen, &[]), Some(Seen::Nothing));
    let ssid = changed(&[
        ("Strength", Value::U8(62)),
        ("Ssid", Value::from(vec![b'a'])),
    ]);
    assert_eq!(seen(ACCESS_POINT, &ssid, &[]), None);
    assert_eq!(seen(DEVICE, &strength, &[]), None);
    assert_eq!(seen(ACCESS_POINT, &strength, &["Flags".to_owned()]), None);
}

#[test]
fn only_settings_signals_mark_the_saved_connections_dirty() {
    assert!(saved_changed(Some(SETTINGS), Some("NewConnection")));
    assert!(saved_changed(Some(SETTINGS), Some("ConnectionRemoved")));
    assert!(saved_changed(Some(CONNECTION), Some("Updated")));
    assert!(!saved_changed(
        Some("org.freedesktop.DBus.Properties"),
        Some("PropertiesChanged")
    ));
    assert!(!saved_changed(Some(SETTINGS), Some("PropertiesChanged")));
}
