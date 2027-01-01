use super::super::state::{AccessPoint, Link, LinkKind, Wifi};
use super::{Internet, State, tip};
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
    let tooltip = tip(&state, |_| None);
    let group = &tooltip.groups()[0];
    assert_eq!(group.pills()[0].text, "Sign in to get online");
    assert_eq!(group.rows()[0].value(), "Guest");
}
