use super::{Link, LinkKind, State, Wifi, Wired, channel};
use crate::features::network::glyphs;

#[test]
fn frequencies_map_to_their_channels() {
    assert_eq!(channel(2412), 1);
    assert_eq!(channel(2437), 6);
    assert_eq!(channel(2484), 14);
    assert_eq!(channel(5180), 36);
    assert_eq!(channel(5500), 100);
    assert_eq!(channel(5975), 5);
    assert_eq!(channel(900), 0);
}

fn state(kind: Option<LinkKind>, cable: bool) -> State {
    State {
        wifi: Some(Wifi::default()),
        wired: Some(Wired {
            active: cable,
            ..Wired::default()
        }),
        link: kind.map(|kind| Link {
            kind,
            ..Link::default()
        }),
        ..State::default()
    }
}

#[test]
fn the_cable_is_shown_over_an_idle_wifi_card() {
    assert!(state(Some(LinkKind::Wired), true).on_cable());
    assert!(!state(Some(LinkKind::Wifi), true).on_cable());
    assert!(state(Some(LinkKind::Other), true).on_cable());
    assert!(!state(None, false).on_cable());
    assert_eq!(
        glyphs::link(&state(Some(LinkKind::Wired), true)),
        "network-wired"
    );
}
