use super::super::state::{AccessPoint, Link, LinkKind, Wifi};
use super::{Internet, State, Tooltip, tip};
#[test]
fn portal_leads_with_the_action_and_keeps_the_network_name() {
    let state = State {
        internet: Internet::Portal,
        link: Some(Link {
            kind: LinkKind::Wifi,
            ..Link::default()
        }),
        wifi: Some(Wifi {
            enabled: true,
            networks: vec![AccessPoint {
                ssid: "Guest".into(),
                active: true,
                ..AccessPoint::default()
            }],
            ..Wifi::default()
        }),
        ..State::default()
    };
    let Tooltip::Details { heading, rows } = tip(&state) else {
        panic!()
    };
    assert_eq!(&*heading, "Sign in to get online");
    assert_eq!(&*rows[0].title, "Guest");
}
