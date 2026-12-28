use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use super::Track;
use crate::{
    features::Local,
    palette,
    rim::{Edge, Tone},
    theme::PEACH,
    wm::{Monitor, Special, Workspace},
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
        specials: Vec::new(),
    }
}

fn with_specials(specials: &[(&str, bool, bool)]) -> Monitor {
    Monitor {
        specials: specials
            .iter()
            .map(|&(name, open, urgent)| Special {
                name: name.to_owned(),
                urgent,
                open,
            })
            .collect(),
        ..monitor(&[(1, true, false), (2, true, false)], 1)
    }
}

fn settle(track: &mut Track) {
    let mut now = Instant::now();
    for _ in 0..600 {
        now += Duration::from_millis(16);
        track.advance(0.016, now);
    }
}

fn update(track: &mut Track, monitor: &Monitor, animate: bool) {
    track.update(Some(monitor), &BTreeMap::new(), animate);
}

#[test]
fn the_light_sits_over_the_active_workspace() {
    let mut track = Track::default();
    let three = monitor(&[(1, true, false), (2, true, false), (3, false, false)], 2);
    update(&mut track, &three, false);
    let rim = track.rim().unwrap();
    assert_eq!(rim.edge, Edge::Bottom);
    assert_eq!(rim.lengths.len(), 3);
    assert_eq!(rim.light, (1.0, 2.0));
    assert_eq!(rim.shown, 1.0);
    assert_eq!(rim.lengths[2].tone, Tone::Faint);
}

#[test]
fn switching_glides_the_light_to_the_new_workspace() {
    let mut track = Track::default();
    update(
        &mut track,
        &monitor(&[(1, true, false), (2, true, false)], 1),
        false,
    );
    update(
        &mut track,
        &monitor(&[(1, true, false), (2, true, false)], 2),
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
    update(
        &mut track,
        &monitor(&[(1, true, false), (2, true, false)], 1),
        false,
    );
    update(&mut track, &monitor(&[(1, true, false)], 1), true);
    settle(&mut track);
    let rim = track.rim().unwrap();
    assert_eq!(rim.shown, 0.0);
    assert_eq!(rim.lengths.len(), 1);
}

#[test]
fn an_urgent_workspace_pulses_slowly() {
    let mut track = Track::default();
    update(
        &mut track,
        &monitor(&[(1, true, false), (2, true, true)], 1),
        false,
    );
    assert_eq!(track.rim().unwrap().lengths[1].tone, Tone::Alarm);
    assert!(!track.is_settled());
    assert!(track.is_drifting());
}

#[test]
fn no_special_workspace_leaves_the_top_edge_alone() {
    let mut track = Track::default();
    update(&mut track, &with_specials(&[]), false);
    assert!(track.top_rim().is_none());
    assert!(!track.special_open());
}

#[test]
fn a_hidden_special_workspace_shows_alone_in_its_own_color() {
    let mut track = Track::default();
    let colors = BTreeMap::from([("music".to_owned(), PEACH)]);
    track.update(
        Some(&with_specials(&[("music", false, false)])),
        &colors,
        false,
    );
    let rim = track.top_rim().unwrap();
    assert_eq!(rim.edge, Edge::Top);
    assert_eq!(rim.shown, 1.0);
    assert_eq!(rim.lit, 0.0);
    assert_eq!(rim.lengths[0].tone, Tone::Hue(PEACH));
    assert!(!track.special_open());
}

#[test]
fn an_open_special_workspace_lights_its_length_in_its_color() {
    let mut track = Track::default();
    let monitor = with_specials(&[("music", false, false), ("term", true, false)]);
    update(&mut track, &monitor, false);
    let rim = track.top_rim().unwrap();
    let term = palette::hashed("term");
    assert_eq!(rim.light, (1.0, 2.0));
    assert_eq!(rim.lit, 1.0);
    assert_eq!(rim.light_color, term);
    assert!(track.special_open());
    assert_eq!(track.special_label(), Some(("term", term)));
}

#[test]
fn hiding_it_fades_the_light_but_keeps_the_name() {
    let mut track = Track::default();
    update(
        &mut track,
        &with_specials(&[("special", true, false)]),
        false,
    );
    update(
        &mut track,
        &with_specials(&[("special", false, false)]),
        true,
    );
    assert!(!track.special_open());
    settle(&mut track);
    assert_eq!(track.top_rim().unwrap().lit, 0.0);
    assert_eq!(
        track.special_label().map(|(label, _)| label),
        Some("Special")
    );
}

#[test]
fn an_urgent_hidden_special_workspace_pulses() {
    let mut track = Track::default();
    update(&mut track, &with_specials(&[("music", false, true)]), false);
    assert_eq!(track.top_rim().unwrap().lengths[0].tone, Tone::Alarm);
    assert!(track.is_drifting());
}

#[test]
fn an_open_special_workspace_softens_the_regular_workspaces_rim() {
    let mut track = Track::default();
    update(
        &mut track,
        &with_specials(&[("special", false, false)]),
        false,
    );
    assert_eq!(track.rim().unwrap().focus, 1.0);

    update(
        &mut track,
        &with_specials(&[("special", true, false)]),
        false,
    );
    assert!(track.rim().unwrap().focus < 0.6);
    assert_eq!(track.top_rim().unwrap().focus, 1.0);
}
