use super::{shown, *};
use crate::features::ai::settings::{Chat, OwnStarter};

fn labels(starters: &[Starter]) -> Vec<&str> {
    starters
        .iter()
        .map(|starter| starter.label.as_str())
        .collect()
}

fn own(label: &str, apps: &[&str]) -> OwnStarter {
    OwnStarter {
        label: label.to_owned(),
        glyph: None,
        fill: format!("{label}: "),
        apps: apps.iter().map(|&app| app.to_owned()).collect(),
    }
}

#[test]
fn the_one_fitting_the_focused_app_comes_first() {
    let chat = Chat::default();
    let browsing = shown(&chat, Some(("zen", Kind::Browser)), 0);
    assert_eq!(labels(&browsing)[0], "Look something up");
    let nothing = shown(&chat, None, 0);
    assert_eq!(labels(&nothing)[0], "Explain a command");
}

#[test]
fn each_opening_shows_another_example() {
    let chat = Chat::default();
    let first = shown(&chat, None, 0)[0].fill.clone();
    let second = shown(&chat, None, 1)[0].fill.clone();
    assert_ne!(first, second);
    assert_eq!(shown(&chat, None, 4)[0].fill, first);
}

#[test]
fn yours_for_an_app_show_only_while_it_is_focused() {
    let chat = Chat {
        starters: vec![own("WoW Forever", &["wow.exe"]), own("Translate", &[])],
        ..Chat::default()
    };
    let playing = shown(&chat, Some(("wow.exe", Kind::Other)), 0);
    assert_eq!(labels(&playing)[0], "WoW Forever");
    assert!(labels(&playing).contains(&"Translate"));
    let elsewhere = shown(&chat, Some(("kitty", Kind::Terminal)), 0);
    assert!(!labels(&elsewhere).contains(&"WoW Forever"));
    let only_yours = Chat {
        builtin_starters: false,
        ..chat
    };
    assert_eq!(labels(&shown(&only_yours, None, 0)), ["Translate"]);
}
