use super::Key;

#[test]
fn debug_never_shows_what_was_typed() {
    let key = Key {
        name: "q".to_owned(),
        typed: Some("Q".to_owned()),
        control: false,
        shift: true,
        alt: false,
    };
    let shown = format!("{key:?}");
    assert!(shown.contains("shift: true"));
    assert!(!shown.contains(['q', 'Q']));
}
