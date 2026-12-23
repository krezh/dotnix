use super::{shown_in, unescaped};

#[test]
fn escapes_are_undone_once() {
    assert_eq!(
        unescaped(r#"sh -c "\\$HOME" a\sb"#),
        r#"sh -c "\$HOME" a b"#
    );
    assert_eq!(unescaped(r"a\;b\"), r"a\;b\");
}

#[test]
fn entries_for_other_desktops_are_left_out() {
    assert!(shown_in("Hyprland", None, None));
    assert!(shown_in("Hyprland:wlroots", Some("GNOME;wlroots;"), None));
    assert!(!shown_in("Hyprland", Some("GNOME;"), None));
    assert!(!shown_in("Hyprland", None, Some("KDE;Hyprland;")));
}
