use super::super::state::Device;
use super::{State, tip};
#[test]
fn low_batteries_lead_and_unknown_levels_stay_unknown() {
    let state = State {
        available: true,
        powered: true,
        devices: [None, Some(90), Some(2)]
            .into_iter()
            .map(|battery| Device {
                connected: true,
                battery,
                ..Device::default()
            })
            .collect(),
        ..State::default()
    };
    let tooltip = tip(&state, None);
    let group = &tooltip.groups()[0];
    let levels: Vec<_> = group
        .rows()
        .iter()
        .filter_map(|row| Some(row.end()?.text()))
        .collect();
    assert_eq!(levels, ["2%", "90%", "—"]);
    assert_eq!(group.pills()[0].text, "1 low");
}
