use super::{entries, query_words};
use crate::{
    features::keybinds::{group::Group, keys::Cap},
    wm::{Held, Keybind},
};

fn bind(held: &[Held], key: &str, action: &str) -> Keybind {
    let verb = action.split_whitespace().next().unwrap_or_default();
    Keybind {
        held: held.to_vec(),
        key: key.to_owned(),
        submap: None,
        name: None,
        about: None,
        group: None,
        action: action.to_owned(),
        command: matches!(verb, "spawn" | "spawn-floating")
            .then(|| action[verb.len()..].trim().to_owned()),
        locked: false,
        repeats: true,
        run: action.to_owned(),
    }
}

fn about(mut bind: Keybind, group: &str, about: &str) -> Keybind {
    bind.group = Some(group.to_owned());
    bind.about = Some(about.to_owned());
    bind
}

#[test]
fn names_island_commands_and_groups_them() {
    let all = entries(vec![
        bind(
            &[Held::Super],
            "R",
            "spawn /nix/store/abc-island-0.1.0/bin/island ctl toggle launcher",
        ),
        bind(&[Held::Alt], "Tab", "spawn island ctl open switcher next"),
        bind(
            &[],
            "XF86MonBrightnessUp",
            "spawn island ctl brightness focused up",
        ),
    ]);
    let launcher = all.iter().find(|entry| entry.name == "Launcher").unwrap();
    assert_eq!(launcher.group, Group::Island);
    assert_eq!(launcher.action, "island ctl toggle launcher");
    assert!(all.iter().any(|entry| entry.name == "Next window"));
    let brighter = all.iter().find(|entry| entry.name == "Brighter").unwrap();
    assert_eq!(brighter.group, Group::Media);
}

#[test]
fn names_actions_from_the_catalog() {
    let all = entries(vec![about(
        bind(&[Held::Super], "Q", "window-close"),
        "Windows",
        "Close the focused window, or the given window",
    )]);
    assert_eq!(all[0].name, "Close window");
    assert_eq!(all[0].group, Group::Windows);
}

#[test]
fn names_a_change_by_its_direction() {
    let change = "Change the focused area's primary extent by a fraction";
    let all = entries(vec![
        about(
            bind(&[Held::Super], "Minus", "window-modify-primary-extent -0.1"),
            "Move & size",
            change,
        ),
        about(
            bind(&[Held::Super], "Equal", "window-modify-primary-extent +0.1"),
            "Move & size",
            change,
        ),
        about(
            bind(&[Held::Super, Held::Shift], "Q", "window-kill"),
            "Windows",
            "Forcefully close the focused or given window's client",
        ),
    ]);
    let names: Vec<&str> = all.iter().map(|entry| entry.name.as_str()).collect();
    assert!(names.contains(&"Shrink area's primary extent"));
    assert!(names.contains(&"Grow area's primary extent"));
    assert!(names.contains(&"Forcefully close window"));
}

#[test]
fn folds_the_digits_into_one_row() {
    let binds = (0..10)
        .map(|index| {
            let key = ((index + 1) % 10).to_string();
            about(
                bind(
                    &[Held::Super],
                    &key,
                    &format!("workspace-switch {} --create", index + 1),
                ),
                "Workspaces",
                "Switch to the selected workspace",
            )
        })
        .collect();
    let all = entries(binds);
    assert_eq!(all.len(), 1);
    let family = &all[0];
    assert_eq!(family.name, "Switch to workspace");
    assert_eq!(family.action, "workspace-switch 1…10 --create");
    assert_eq!(
        family.keys,
        vec![
            Cap::Held("Super"),
            Cap::Key("1".to_owned()),
            Cap::Through,
            Cap::Key("0".to_owned())
        ]
    );
    assert_eq!(family.members.len(), 10);
    assert!(family.matches(&query_words("workspace 4")));
    assert!(family.matches(&query_words("super+4")));
}

#[test]
fn folds_the_arrows_into_one_cap() {
    let all = entries(
        ["Left", "Right", "Up", "Down"]
            .into_iter()
            .map(|key| {
                let mut bind = bind(
                    &[Held::Super],
                    key,
                    &format!("window-focus-{}", key.to_lowercase()),
                );
                bind.name = Some(format!("Move focus {}", key.to_lowercase()));
                bind
            })
            .collect(),
    );
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].name, "Move focus");
    assert_eq!(all[0].keys[1], Cap::Key("←↑↓→".to_owned()));
    assert_eq!(all[0].action, "window-focus-left · up · down · right");
}

#[test]
fn keeps_two_digits_apart() {
    let all = entries(vec![
        bind(&[Held::Super], "1", "workspace-switch 1"),
        bind(&[Held::Super], "2", "workspace-switch 2"),
    ]);
    assert_eq!(all.len(), 2);
}

#[test]
fn puts_a_submap_in_its_own_group() {
    let mut narrower = bind(&[], "Left", "window-modify-primary-extent -0.05");
    narrower.submap = Some("resize".to_owned());
    let all = entries(vec![narrower]);
    assert_eq!(all[0].group, Group::Submap("resize".to_owned()));
}

#[test]
fn search_takes_every_word() {
    let all = entries(vec![about(
        bind(&[Held::Super, Held::Shift], "Q", "window-kill"),
        "Windows",
        "Kill the focused window",
    )]);
    assert!(all[0].matches(&query_words("kill super")));
    assert!(all[0].matches(&query_words("shift+q")));
    assert!(!all[0].matches(&query_words("kill alt")));
}
