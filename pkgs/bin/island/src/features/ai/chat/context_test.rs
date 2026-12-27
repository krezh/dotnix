use super::{Kind, command, file, focused, kind, offers, without_app};
use crate::{
    features::Suggestion,
    wm::{Place, Window},
};

fn window(class: &str, title: &str) -> Window {
    Window {
        address: "0x1".to_owned(),
        id: "1".to_owned(),
        class: class.to_owned(),
        title: title.to_owned(),
        place: Place::Workspace {
            id: "1".to_owned(),
            name: "1".to_owned(),
        },
        monitor: "DP-1".to_owned(),
        x: 0,
        y: 0,
        width: 100,
        height: 100,
        floating: false,
        urgent: false,
    }
}

fn playing() -> Suggestion {
    Suggestion {
        app: "Spotify".to_owned(),
        glyph: "tab-media",
        tint: 0,
        from: "Playing · Moderat, Bad Kingdom".to_owned(),
        about: "the song".to_owned(),
        question: "Tell me about “Bad Kingdom” by Moderat".to_owned(),
    }
}

#[test]
fn apps_are_sorted_by_their_class() {
    assert_eq!(kind("kitty"), Kind::Terminal);
    assert_eq!(kind("com.mitchellh.ghostty"), Kind::Terminal);
    assert_eq!(kind("dev.rockorager.monstar"), Kind::Terminal);
    assert_eq!(kind("zen"), Kind::Browser);
    assert_eq!(kind("dev.zed.Zed"), Kind::Editor);
    assert_eq!(kind("wow.exe"), Kind::Other);
}

#[test]
fn a_terminal_offers_only_a_command() {
    assert_eq!(
        command("nix flake update --commit-lock-file"),
        Some("nix flake update --commit-lock-file")
    );
    assert_eq!(command("~/dotnix"), None);
    assert_eq!(command("fish"), None);
    assert_eq!(command("krezh@thor: ~/dotnix"), None);
}

#[test]
fn titles_lose_the_app_name() {
    assert_eq!(
        without_app("Hyprland 0.52 release notes — Zen Browser", "Zen Browser"),
        "Hyprland 0.52 release notes"
    );
    assert_eq!(
        without_app("Pull requests - Mozilla Firefox", "Firefox"),
        "Pull requests"
    );
    assert_eq!(without_app("A - B notes", "Firefox"), "A - B notes");
    assert_eq!(file("converse.rs — island"), "converse.rs");
}

#[test]
fn a_game_is_offered_as_the_start_of_a_question() {
    let offer = focused(&window("wow.exe", "World of Warcraft")).unwrap();
    assert!(offer.open);
    assert_eq!(offer.question, "In World of Warcraft, ");
    assert_eq!(offer.from, "World of Warcraft · wow.exe");
}

#[test]
fn the_focused_app_comes_first_and_ignored_apps_are_left_out() {
    let terminal = window("kitty", "nix flake update --commit-lock-file");
    let both = offers(Some(&terminal), vec![playing()], &[]);
    assert_eq!(both.len(), 2);
    assert_eq!(
        both[0].question,
        "Explain what this does: nix flake update --commit-lock-file"
    );
    let ignoring = offers(
        Some(&terminal),
        vec![playing()],
        &["KITTY".to_owned(), "spotify".to_owned()],
    );
    assert!(ignoring.is_empty());
}
