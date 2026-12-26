use super::{Class, Entry, FILTERS, Filter};
use crate::features::clipboard::entry::Kind;

#[test]
fn pinning_does_not_change_the_content_tab() {
    let mut entry = Entry {
        id: 1,
        kind: Kind::Image,
        class: Class::Picture,
        mime: "image/png".into(),
        text: String::new(),
        chars: 0,
        size: 0,
        dimensions: None,
        used: 0,
        pinned: false,
        preview: None,
    };
    let tabs = |entry: &Entry| {
        FILTERS
            .iter()
            .copied()
            .filter(|tab| tab.admits(entry))
            .map(Filter::label)
            .collect::<Vec<_>>()
    };
    assert_eq!(tabs(&entry), ["All", "Images"]);
    entry.pinned = true;
    assert_eq!(tabs(&entry), ["All", "Pinned", "Images"]);
    assert_eq!(Filter::Content(Class::Picture).empty().0, "clipboard-image");
}
