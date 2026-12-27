use super::super::state::Device;
use super::{State, Tooltip, tip};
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
    let Tooltip::Details { rows, .. } = tip(&state) else {
        panic!()
    };
    assert_eq!(&*rows[0].time, "2%");
    assert_eq!(&*rows[2].time, "—");
}
