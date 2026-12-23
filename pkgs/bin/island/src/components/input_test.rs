use super::{Edit, edit, masked};
use crate::{key::Key, secret::SecretString};

#[derive(Clone, Copy, Default)]
struct Modifiers {
    control: bool,
    shift: bool,
}

fn key(key: &str, modifiers: Modifiers, typed: Option<&str>) -> Key {
    Key {
        name: key.to_owned(),
        typed: typed.map(str::to_owned),
        control: modifiers.control,
        shift: modifiers.shift,
        alt: false,
    }
}

fn plain(key_name: &str, typed: &str) -> Key {
    key(key_name, Modifiers::default(), Some(typed))
}

#[test]
fn typing_appends_and_backspace_removes() {
    let mut text = String::new();
    assert_eq!(edit(&mut text, &plain("h", "h")), Edit::Changed);
    assert_eq!(edit(&mut text, &plain("i", "i")), Edit::Changed);
    assert_eq!(text, "hi");
    assert_eq!(
        edit(&mut text, &key("backspace", Modifiers::default(), None)),
        Edit::Changed
    );
    assert_eq!(text, "h");
}

#[test]
fn enter_sends_and_shift_enter_breaks_the_line() {
    let mut text = "first".to_owned();
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    assert_eq!(edit(&mut text, &key("enter", shift, None)), Edit::Changed);
    assert_eq!(text, "first\n");
    assert_eq!(
        edit(&mut text, &key("enter", Modifiers::default(), None)),
        Edit::Send
    );
    assert_eq!(
        edit(&mut text, &key("escape", Modifiers::default(), None)),
        Edit::Cancel
    );
}

#[test]
fn control_keys_edit_words_and_clear() {
    let control = Modifiers {
        control: true,
        ..Modifiers::default()
    };
    let mut text = "jj new  @-  ".to_owned();
    assert_eq!(
        edit(&mut text, &key("backspace", control, None)),
        Edit::Changed
    );
    assert_eq!(text, "jj new  ");
    assert_eq!(
        edit(&mut text, &key("u", control, Some("u"))),
        Edit::Changed
    );
    assert_eq!(text, "");
    assert_eq!(
        edit(&mut text, &key("c", control, Some("c"))),
        Edit::Ignored
    );
}

#[test]
fn a_word_goes_up_to_a_space_of_any_width() {
    let control = Modifiers {
        control: true,
        ..Modifiers::default()
    };
    for space in ['\u{a0}', '\u{2003}', '\u{3000}'] {
        let mut text = format!("one{space}two");
        edit(&mut text, &key("backspace", control, None));
        assert_eq!(text, format!("one{space}"));
    }
}

#[test]
fn a_secret_edits_like_any_other_text() {
    let mut text = SecretString::default();
    for typed in ["p", "ä", " ", "q", "ö"] {
        assert_eq!(edit(&mut text, &plain(typed, typed)), Edit::Changed);
    }
    let backspace = key("backspace", Modifiers::default(), None);
    edit(&mut text, &backspace);
    assert_eq!(text.as_str(), "pä q");
    let control = Modifiers {
        control: true,
        ..Modifiers::default()
    };
    edit(&mut text, &key("backspace", control, None));
    assert_eq!(text.as_str(), "pä ");
    edit(&mut text, &key("u", control, None));
    assert!(text.is_empty());
    assert_eq!(edit(&mut text, &backspace), Edit::Changed);
}

#[test]
fn masking_shows_one_dot_for_each_character() {
    assert_eq!(masked("pä🔒").to_string(), "•••");
}
