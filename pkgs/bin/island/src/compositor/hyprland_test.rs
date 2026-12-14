use std::collections::BTreeSet;

use serde_json::json;

use super::{RawClient, RawMonitor, RawWorkspace, specials_of, urgent_special, windows_of};
use crate::wm::Place;

fn workspaces() -> Vec<RawWorkspace> {
    serde_json::from_value(json!([
        {"id": 1, "type": "normal", "name": "1", "monitor": "DP-1", "windows": 2},
        {"type": "special", "name": "special:special", "monitor": "DP-1", "windows": 1},
        {"type": "special", "name": "special:music", "monitor": "DP-2", "windows": 3},
        {"type": "special", "name": "special:empty", "monitor": "DP-2", "windows": 0}
    ]))
    .unwrap()
}

#[test]
fn special_workspaces_holding_windows_are_listed_by_name() {
    let urgent = BTreeSet::from([urgent_special("music")]);
    let specials = specials_of(&workspaces(), &[], Some("special"), &urgent);
    let listed: Vec<_> = specials
        .iter()
        .map(|special| (special.name.as_str(), special.open, special.urgent))
        .collect();
    assert_eq!(listed, [("music", false, true), ("special", true, false)]);
}

#[test]
fn an_empty_special_workspace_shows_while_open() {
    let shown = ["empty".to_owned()];
    let specials = specials_of(&workspaces(), &shown, Some("empty"), &BTreeSet::new());
    let names: Vec<_> = specials
        .iter()
        .map(|special| special.name.as_str())
        .collect();
    assert_eq!(names, ["empty", "music", "special"]);
    assert!(specials[0].open);
}

#[test]
fn a_monitor_names_the_special_workspace_over_it() {
    let monitor: RawMonitor = serde_json::from_value(json!({
        "id": 0, "name": "DP-1", "focused": true,
        "activeWorkspace": {"id": 1, "type": "normal", "name": "1"},
        "specialWorkspace": {"type": "special", "name": "special:music"},
        "x": 0, "y": 0, "width": 2560.0, "height": 1440.0, "scale": 1.0
    }))
    .unwrap();
    let special = monitor
        .special_workspace
        .as_ref()
        .and_then(|at| at.special());
    assert_eq!(special.as_deref(), Some("music"));
}

#[test]
fn windows_in_a_special_workspace_are_placed_there() {
    let monitors: Vec<RawMonitor> = serde_json::from_value(json!([{
        "id": 0, "name": "DP-1", "focused": true,
        "activeWorkspace": {"id": 1, "name": "1"},
        "specialWorkspace": {"name": ""},
        "x": 0, "y": 0, "width": 2560.0, "height": 1440.0, "scale": 1.0
    }]))
    .unwrap();
    let clients: Vec<RawClient> = serde_json::from_value(json!([
        {"address": "0xa", "workspace": {"type": "special", "name": "special:special"}, "monitor": 0},
        {"address": "0xb", "workspace": {"id": 1, "type": "normal", "name": "1"}, "monitor": 0}
    ]))
    .unwrap();
    let places: Vec<_> = windows_of(&clients, &monitors)
        .into_iter()
        .map(|window| window.place)
        .collect();
    assert_eq!(
        places,
        [
            Place::Special("special".to_owned()),
            Place::Workspace {
                id: "1".to_owned(),
                name: "1".to_owned()
            }
        ]
    );
}
