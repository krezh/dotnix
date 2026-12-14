use super::*;

fn listed(json: &str) -> Vec<ListedWindow> {
    serde_json::from_str(json).unwrap()
}

#[test]
fn matches_app_ids_whole_or_by_prefix() {
    assert!(app_id_matches("gamescope", "gamescope"));
    assert!(!app_id_matches("gamescope", "gamescope-wl"));
    assert!(app_id_matches("steam_app_*", "steam_app_570"));
    assert!(app_id_matches("steam_app_*", "steam_app_default"));
    assert!(!app_id_matches("steam_app_*", "steam"));
}

#[test]
fn follows_matching_windows_with_the_focused_one_first() {
    let windows = matching_windows(
        listed(
            r#"[
                {"id": "a1", "app_id": "steam_app_570", "title": "Dota 2", "active": false},
                {"id": "b2", "app_id": "kitty", "title": "shell", "active": false},
                {"id": "c3", "app_id": "gamescope", "title": "Game", "active": true},
                {"id": "", "app_id": "gamescope", "title": "Unmapped", "active": false}
            ]"#,
        ),
        &["gamescope".to_string(), "steam_app_*".to_string()],
    );

    assert_eq!(windows.len(), 2);
    assert_eq!(windows[0].address, "a1");
    assert_eq!(
        windows[0].capture_handle,
        CaptureHandle::Foreign("a1".to_string())
    );
    assert_eq!(windows[0].focus_history_id, 1);
    assert_eq!(windows[1].class, "gamescope");
    assert_eq!(windows[1].focus_history_id, 0);
}
