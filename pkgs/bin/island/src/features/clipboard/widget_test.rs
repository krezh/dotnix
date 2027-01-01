use super::super::{
    class::Class,
    entry::{Entry, Kind},
    state::State,
};
#[test]
fn counts_only_even_for_pinned_text() {
    let entry = Entry {
        id: 1,
        kind: Kind::Text,
        class: Class::Text,
        mime: String::new(),
        text: "Secret".into(),
        chars: 6,
        size: 6,
        dimensions: None,
        used: 0,
        pinned: true,
        preview: None,
    };
    let state = State {
        entries: std::sync::Arc::new(vec![entry]),
        ..State::default()
    };
    let tooltip = super::tip(&state, None);
    let row = &tooltip.groups()[0].rows()[0];
    assert_eq!((row.label(), row.value()), ("Clipboard", "1 item"));
    assert_eq!(row.end().map(|figure| figure.text()), Some("1 pinned"));
}
