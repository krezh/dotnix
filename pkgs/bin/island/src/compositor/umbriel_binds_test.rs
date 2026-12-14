use serde_json::json;

use super::{catalog_of, chord_of, parse, words};
use crate::wm::Held;

const HELP: &str = "Usage: umbriel msg <action> [args...]

Available actions, grouped as the cheatsheet groups them:

Apps
  spawn <cmd...>           Run a command with a launch activation token

Windows
  window-close [<window-id>]            Close the focused window, or the given window
  workspace-switch <name> [--create] | --index <1-64>        Switch to the selected workspace

These actions also complete in bash, zsh, and fish: load `umbriel completions <shell>`.
";

#[test]
fn reads_the_catalog() {
    let catalog = catalog_of(HELP);
    assert_eq!(
        catalog.0.get("window-close"),
        Some(&(
            "Windows".to_owned(),
            "Close the focused window, or the given window".to_owned()
        ))
    );
    assert_eq!(
        catalog
            .0
            .get("workspace-switch")
            .map(|(_, about)| about.as_str()),
        Some("Switch to the selected workspace")
    );
    assert_eq!(catalog.0.len(), 3);
}

#[test]
fn reads_chords() {
    assert_eq!(
        chord_of("Mod+Shift+Return"),
        Some((vec![Held::Super, Held::Shift], "Return".to_owned()))
    );
    assert_eq!(
        chord_of("Shift+Ctrl+Escape"),
        Some((vec![Held::Ctrl, Held::Shift], "Escape".to_owned()))
    );
    assert_eq!(
        chord_of("XF86AudioMute"),
        Some((vec![], "XF86AudioMute".to_owned()))
    );
}

#[test]
fn reads_both_forms_of_a_keybind() {
    let catalog = catalog_of(HELP);
    let binds = parse(
        &json!({
            "Mod+Q": { "action": "window-close", "repeat": false },
            "Mod+1": "workspace-switch 1 --create",
            "Mod+Return": { "action": "spawn /nix/store/abc-ghostty/bin/ghostty +new-window", "repeat": false },
            "XF86AudioMute": { "action": "spawn wpctl set-mute", "allow_when_locked": true },
            "Left": { "action": "window-close", "submap": "resize" },
        }),
        &catalog,
    );
    let close = binds.iter().find(|bind| bind.key == "Q").unwrap();
    assert!(!close.repeats);
    assert_eq!(close.group.as_deref(), Some("Windows"));
    let one = binds.iter().find(|bind| bind.key == "1").unwrap();
    assert!(one.repeats);
    assert_eq!(one.action, "workspace-switch 1 --create");
    let term = binds.iter().find(|bind| bind.key == "Return").unwrap();
    assert_eq!(
        term.command.as_deref(),
        Some("/nix/store/abc-ghostty/bin/ghostty +new-window")
    );
    assert!(
        binds
            .iter()
            .find(|bind| bind.key == "XF86AudioMute")
            .unwrap()
            .locked
    );
    assert_eq!(
        binds
            .iter()
            .find(|bind| bind.key == "Left")
            .unwrap()
            .submap
            .as_deref(),
        Some("resize")
    );
}

#[test]
fn hands_a_spawn_over_as_one_word() {
    assert_eq!(
        words("spawn-floating ghostty +new-window"),
        vec!["spawn-floating", "ghostty +new-window"]
    );
    assert_eq!(
        words("workspace-switch 3 --create"),
        vec!["workspace-switch", "3", "--create"]
    );
}
