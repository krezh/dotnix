use super::*;
use crate::features::{check_settings, parse_settings};

fn keys(raw: &str) -> Option<Shortcut> {
    let section = toml::from_str(raw).unwrap();
    parse_settings::<Settings>(&section).unwrap().paste.keys
}

#[test]
fn pastes_with_the_usual_keys_unless_told_otherwise() {
    let paste = Paste::default();
    assert_eq!(paste.keys, Shortcut::parse("ctrl+v").unwrap());
    assert_eq!(
        paste.terminal_keys,
        Shortcut::parse("ctrl+shift+v").unwrap()
    );
    assert!(paste.keys.is_some() && paste.terminal_keys.is_some());
    assert_eq!(
        keys("[paste]\nkeys = 'shift+insert'"),
        Shortcut::parse("shift+insert").unwrap()
    );
    assert_eq!(keys("[paste]\nkeys = ''"), None);
}

#[test]
fn keys_it_cannot_press_are_refused() {
    let section = toml::from_str("[paste]\nterminal_keys = 'hyper+v'").unwrap();
    let error = check_settings("clipboard", &section).unwrap_err();
    assert!(error.contains("unknown modifier 'hyper'"), "{error}");
    assert!(error.contains("paste.terminal_keys"), "{error}");
}
