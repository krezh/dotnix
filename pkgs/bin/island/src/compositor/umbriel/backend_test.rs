use serde_json::json;

use super::{RawOutput, RawWindow, RawWorkspace, refocus, snapshot, windows_of};
use crate::wm::Place;

fn outputs() -> Vec<RawOutput> {
    serde_json::from_value(json!([
        {
            "name": "DP-1", "enabled": true, "focused": true, "active_workspace": "ws-b",
            "position": {"x": 0, "y": 0}, "logical_size": {"width": 2560, "height": 1440}
        },
        {
            "name": "DP-2", "enabled": true, "focused": false, "active_workspace": "ws-c",
            "position": {"x": 2560, "y": 0}, "logical_size": {"width": 1920, "height": 1080}
        },
        {
            "name": "HDMI-A-1", "enabled": false, "active_workspace": "",
            "position": {"x": 0, "y": 0}, "logical_size": {"width": 0, "height": 0}
        }
    ]))
    .unwrap()
}

fn workspaces() -> Vec<RawWorkspace> {
    serde_json::from_value(json!([
        {"id": "ws-b", "name": "2", "index": 2, "output": "DP-1", "occupied": true, "urgent": false},
        {"id": "ws-a", "name": "1", "index": 1, "output": "DP-1", "occupied": false, "urgent": true},
        {"id": "ws-c", "name": "chat", "index": 1, "output": "DP-2", "occupied": true, "urgent": false},
        {"id": "ws-d", "name": "spare", "index": null, "output": null, "occupied": false}
    ]))
    .unwrap()
}

fn windows() -> Vec<RawWindow> {
    serde_json::from_value(json!([
        {
            "id": "w1", "workspace": "ws-b", "scratchpad": "", "active": false, "app_id": "kitty",
            "title": "shell", "output": "DP-1", "floating": false, "fullscreen": false,
            "visible": true, "tab_hidden": false, "urgent": false, "x": 10, "y": 20, "w": 800, "h": 600
        },
        {
            "id": "w2", "workspace": "ws-c", "scratchpad": "", "active": true, "app_id": "serein",
            "title": "chat", "output": "DP-2", "floating": true, "fullscreen": true,
            "visible": true, "tab_hidden": false, "urgent": false, "x": 2600, "y": 40, "w": 900, "h": 700
        },
        {
            "id": "w3", "workspace": "", "scratchpad": "term", "active": false, "app_id": "kitty",
            "title": "dropdown", "output": "DP-1", "visible": false, "x": 0, "y": 0, "w": 100, "h": 100
        },
        {
            "id": "w4", "workspace": "ws-b", "scratchpad": "", "app_id": "zen", "title": "tab",
            "output": "DP-1", "tab_hidden": true, "x": 10, "y": 20, "w": 800, "h": 600
        }
    ]))
    .unwrap()
}

#[test]
fn monitors_list_their_workspaces_in_order() {
    let snapshot = snapshot(&outputs(), &workspaces(), &windows());
    assert_eq!(snapshot.monitors.len(), 2);
    let first = &snapshot.monitors[0];
    assert_eq!(first.name, "DP-1");
    assert!(first.focused);
    assert_eq!(first.active.as_deref(), Some("ws-b"));
    let ids: Vec<&str> = first.workspaces.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(ids, ["ws-a", "ws-b"]);
    assert!(first.workspaces[0].urgent);
    assert!(!first.workspaces[0].occupied);
    assert!(!first.fullscreen);
    let second = &snapshot.monitors[1];
    assert_eq!((second.x, second.width, second.height), (2560, 1920, 1080));
    assert!(second.fullscreen);
}

#[test]
fn every_monitor_lists_the_scratchpads_open_only_where_shown() {
    let mut raw = windows();
    raw.push(
        serde_json::from_value(json!({
            "id": "w5", "workspace": "", "scratchpad": "music", "app_id": "spotify",
            "title": "player", "output": "DP-2", "visible": true, "urgent": false
        }))
        .unwrap(),
    );
    raw[2].urgent = true;
    let snapshot = snapshot(&outputs(), &workspaces(), &raw);
    let of = |monitor: usize| {
        snapshot.monitors[monitor]
            .specials
            .iter()
            .map(|special| (special.name.as_str(), special.open, special.urgent))
            .collect::<Vec<_>>()
    };
    assert_eq!(of(0), [("music", false, false), ("term", false, true)]);
    assert_eq!(of(1), [("music", true, false), ("term", false, true)]);
}

#[test]
fn windows_sit_relative_to_their_output() {
    let mut order = Vec::new();
    refocus(&mut order, &windows());
    let listed = windows_of(&outputs(), &workspaces(), &windows(), &order);
    let ids: Vec<&str> = listed.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(ids, ["w2", "w1", "w3"]);
    let chat = &listed[0];
    assert_eq!((chat.x, chat.y), (40, 40));
    assert_eq!(chat.class, "serein");
    assert_eq!(
        chat.place,
        Place::Workspace {
            id: "ws-c".to_owned(),
            name: "chat".to_owned()
        }
    );
    assert_eq!(listed[2].place, Place::Special("term".to_owned()));
}

#[test]
fn the_focused_window_comes_first_and_stays_ahead() {
    let mut raw = windows();
    let mut order = Vec::new();
    refocus(&mut order, &raw);
    assert_eq!(order, ["w2", "w1", "w3", "w4"]);
    raw[1].active = false;
    raw[0].active = true;
    refocus(&mut order, &raw);
    assert_eq!(order, ["w1", "w2", "w3", "w4"]);
    raw[0].active = false;
    refocus(&mut order, &raw);
    assert_eq!(order, ["w1", "w2", "w3", "w4"]);
    raw.remove(1);
    refocus(&mut order, &raw);
    assert_eq!(order, ["w1", "w3", "w4"]);
}
