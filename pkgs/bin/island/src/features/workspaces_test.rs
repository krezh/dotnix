use std::time::{Duration, Instant};

use super::Track;
use crate::{
    features::Local,
    rim::Tone,
    wm::{Monitor, Workspace},
};

fn monitor(ids: &[(i64, bool, bool)], active: i64) -> Monitor {
    Monitor {
        name: "DP-1".to_owned(),
        x: 0,
        y: 0,
        width: 2560,
        height: 1440,
        focused: true,
        active: Some(active.to_string()),
        fullscreen: false,
        workspaces: ids
            .iter()
            .map(|&(id, occupied, urgent)| Workspace {
                id: id.to_string(),
                occupied,
                urgent,
            })
            .collect(),
    }
}

fn settle(track: &mut Track) {
    let mut now = Instant::now();
    for _ in 0..600 {
        now += Duration::from_millis(16);
        track.advance(0.016, now);
    }
}

#[test]
fn the_light_sits_over_the_active_workspace() {
    let mut track = Track::default();
    let three = monitor(&[(1, true, false), (2, true, false), (3, false, false)], 2);
    track.update(Some(&three), false);
    let rim = track.rim().unwrap();
    assert_eq!(rim.lengths.len(), 3);
    assert_eq!(rim.light, (1.0, 2.0));
    assert_eq!(rim.shown, 1.0);
    assert_eq!(rim.lengths[2].tone, Tone::Faint);
}

#[test]
fn switching_glides_the_light_to_the_new_workspace() {
    let mut track = Track::default();
    track.update(
        Some(&monitor(&[(1, true, false), (2, true, false)], 1)),
        false,
    );
    track.update(
        Some(&monitor(&[(1, true, false), (2, true, false)], 2)),
        true,
    );
    assert_eq!(track.rim().unwrap().light, (0.0, 1.0));
    assert!(!track.is_settled());
    settle(&mut track);
    assert_eq!(track.rim().unwrap().light, (1.0, 2.0));
}

#[test]
fn one_workspace_hides_the_rim() {
    let mut track = Track::default();
    track.update(
        Some(&monitor(&[(1, true, false), (2, true, false)], 1)),
        false,
    );
    track.update(Some(&monitor(&[(1, true, false)], 1)), true);
    settle(&mut track);
    let rim = track.rim().unwrap();
    assert_eq!(rim.shown, 0.0);
    assert_eq!(rim.lengths.len(), 1);
}

#[test]
fn an_urgent_workspace_pulses_slowly() {
    let mut track = Track::default();
    track.update(
        Some(&monitor(&[(1, true, false), (2, true, true)], 1)),
        false,
    );
    assert_eq!(track.rim().unwrap().lengths[1].tone, Tone::Alarm);
    assert!(!track.is_settled());
    assert!(track.is_drifting());
}
