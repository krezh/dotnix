use super::super::state::Device;
use super::{AudioState, Tooltip, tip};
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
    let Tooltip::Details { rows, .. } = tip(&state) else {
        panic!()
    };
    assert_eq!(rows[0].tag.as_deref(), Some("42%"));
    assert_eq!(rows[1].tag.as_deref(), Some("Muted"));
}
