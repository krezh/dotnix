use super::super::state::Device;
use super::{AudioState, tip};
#[test]
fn microphone_mute_is_independent_of_output_volume() {
    let state = AudioState {
        connected: true,
        sinks: vec![Device {
            volume: 0.42,
            ..Device::default()
        }],
        sources: vec![Device {
            muted: true,
            ..Device::default()
        }],
        ..AudioState::default()
    };
    let tooltip = tip(&state, |_| None);
    let ends: Vec<_> = tooltip.groups()[0]
        .rows()
        .iter()
        .filter_map(|row| Some(row.end()?.text()))
        .collect();
    assert_eq!(ends, ["42%", "Muted"]);
}
