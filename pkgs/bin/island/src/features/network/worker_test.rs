use super::{Glance, nm, push, saved_changed};
use crate::{
    components::card::SLOTS,
    features::network::state::{AccessPoint, Link, LinkKind, State, Wifi, Wired},
};

#[test]
fn a_history_keeps_only_as_many_samples_as_a_chart_shows() {
    let mut history = Vec::new();
    for value in 0..(SLOTS + 5) {
        push(&mut history, value as f32);
    }
    assert_eq!(history.len(), SLOTS);
    assert_eq!(history[0], 5.0);
}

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

#[test]
fn only_settings_signals_mark_the_saved_connections_dirty() {
    assert!(saved_changed(Some(nm::SETTINGS), Some("NewConnection")));
    assert!(saved_changed(Some(nm::SETTINGS), Some("ConnectionRemoved")));
    assert!(saved_changed(Some(nm::CONNECTION), Some("Updated")));
    assert!(!saved_changed(
        Some("org.freedesktop.DBus.Properties"),
        Some("PropertiesChanged")
    ));
    assert!(!saved_changed(
        Some(nm::SETTINGS),
        Some("PropertiesChanged")
    ));
}

#[test]
fn a_join_logs_the_network_but_never_its_password() {
    let request =
        crate::features::network::runtime::Request::Join("home".to_owned(), "hunter2".into());
    let logged = format!("{request:?}");
    assert!(logged.contains("home"));
    assert!(!logged.contains("hunter2"));
}
