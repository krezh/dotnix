use super::*;
use crate::features::downloads::state::{Adding, WANTED};

fn typing(text: &str) -> View {
    View {
        link: text.to_owned(),
        focused: true,
        ..View::default()
    }
}

fn state(added: u64, refused: u64, pasted: Option<(u64, &str)>) -> State {
    State {
        enabled: true,
        adding: Adding {
            added,
            refused,
            reason: "no".to_owned(),
        },
        pasted: pasted.map(|(number, text)| (number, text.to_owned())),
        ..State::default()
    }
}

#[test]
fn a_link_leaves_the_field_once_the_engine_took_it() {
    let mut view = typing(" https://h.org/a ");
    assert_eq!(view.submit().as_deref(), Some("https://h.org/a"));
    assert_eq!(view.submit(), None, "handed over once");
    assert!(!view.link.is_empty());
    view.sync(&state(1, 0, None), true);
    assert!(view.link.is_empty() && !view.busy);
}

#[test]
fn a_refused_link_stays_to_be_put_right() {
    let mut view = typing("https://h.org/a");
    view.submit();
    view.sync(&state(0, 1, None), true);
    assert!(view.wrong && !view.busy);
    assert_eq!(
        (view.link.as_str(), view.reason.as_str()),
        ("https://h.org/a", "no")
    );
    view.typed();
    assert!(!view.wrong);
}

#[test]
fn what_is_no_link_is_never_handed_over() {
    let mut view = typing("h.org/a");
    assert_eq!(view.submit(), None);
    assert!(view.wrong && !view.busy);
    assert_eq!(view.reason, WANTED);
    assert_eq!(typing("  ").submit(), None);
}

#[test]
fn another_island_s_link_does_not_empty_this_one_s_field() {
    let mut view = typing("https://h.org/a");
    view.sync(&state(1, 0, None), true);
    assert_eq!(view.link, "https://h.org/a");
}

#[test]
fn a_paste_goes_into_the_field_once_and_only_while_it_is_typed_in() {
    let mut view = typing("");
    let pasted = state(0, 0, Some((1, "https://h.org/a\n")));
    view.sync(&pasted, true);
    view.sync(&pasted, true);
    assert_eq!(view.link, "https://h.org/a");

    let mut other = View::default();
    other.sync(&pasted, true);
    assert!(other.link.is_empty());
}
