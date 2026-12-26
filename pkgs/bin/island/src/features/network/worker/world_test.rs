use super::Glance;
use crate::features::network::state::{AccessPoint, Link, LinkKind, State, Wifi, Wired};

#[test]
fn traffic_alone_does_not_change_what_the_bar_shows() {
    let mut state = State {
        reachable: true,
        wifi: Some(Wifi {
            enabled: true,
            networks: vec![AccessPoint {
                ssid: "Plexuz".to_owned(),
                strength: 82,
                active: true,
                ..AccessPoint::default()
            }],
            ..Wifi::default()
        }),
        ..State::default()
    };
    let before = Glance::of(&state);
    state.traffic.rx_rate = 1e6;
    assert!(Glance::of(&state) == before);
    state.wifi.as_mut().unwrap().networks[0].strength = 40;
    assert!(Glance::of(&state) != before);
}

#[test]
fn moving_from_wifi_to_the_cable_changes_what_the_bar_shows() {
    let link = |kind| {
        Some(Link {
            kind,
            ..Link::default()
        })
    };
    let mut state = State {
        wifi: Some(Wifi {
            enabled: true,
            ..Wifi::default()
        }),
        wired: Some(Wired {
            active: true,
            ..Wired::default()
        }),
        link: link(LinkKind::Wifi),
        ..State::default()
    };
    let before = Glance::of(&state);
    state.link = link(LinkKind::Wired);
    assert!(Glance::of(&state) != before);
}
