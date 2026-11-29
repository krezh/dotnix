use std::collections::HashMap;

use zbus::{OwnedVariant as OwnedValue, Variant as Value};

use super::{ACCESS_POINT, DEVICE, Properties, Security, Seen, security, seen};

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
fn access_point_flags_read_as_what_joining_needs() {
    assert_eq!(security(0, 0, 0), Security::Open);
    assert_eq!(security(0x1, 0, 0x100), Security::Wpa2);
    assert_eq!(security(0x1, 0, 0x400), Security::Wpa3);
    assert_eq!(security(0x1, 0, 0x500), Security::Wpa3);
    assert_eq!(security(0x1, 0x200, 0), Security::Enterprise);
}
