use super::{Entry, Settings, Slot, TrayItem, offers_activate, visible};

#[test]
fn an_item_that_only_has_a_menu_says_so_by_leaving_activate_out() {
    let item = |methods: &str| {
        format!("<node><interface name=\"org.kde.StatusNotifierItem\">{methods}</interface></node>")
    };
    assert!(!offers_activate(&item(
        "<method name=\"Scroll\"/><method name=\"SecondaryActivate\"/>"
    )));
    assert!(offers_activate(&item("<method name=\"Activate\"/>")));
    assert!(offers_activate("<node/>"));
}

fn entry(title: &str) -> Entry {
    Entry {
        bus: "org.example.Item".to_owned(),
        owner: ":1.7".to_owned(),
        path: "/Item".to_owned(),
        menu: None,
        item: TrayItem {
            key: "org.example.Item/Item".to_owned(),
            id: title.to_owned(),
            title: title.to_owned(),
            icon: None,
            has_menu: false,
            item_is_menu: false,
            attention: false,
            pinned: false,
        },
        icon_source: None,
        passive: false,
    }
}

fn titles(slots: &[Slot]) -> Vec<String> {
    visible(slots, &[], &Settings::default())
        .into_iter()
        .map(|item| item.title)
        .collect()
}

#[test]
fn an_item_that_does_not_answer_holds_up_no_other() {
    let mut slots = [
        Slot::new("org.example.Frozen".to_owned(), "/Item".to_owned()),
        Slot::new("org.example.Item".to_owned(), "/Item".to_owned()),
    ];
    assert!(slots.iter_mut().all(|slot| slot.begin(true)));
    assert_eq!(slots[1].loaded(Ok(Box::new(entry("Quick")))), None);
    assert_eq!(titles(&slots), ["Quick"]);
    assert!(slots[1].is_of(":1.7") && slots[1].is_of("org.example.Item"));
    assert_eq!(slots[0].loaded(Err("no answer".to_owned())), None);
    assert_eq!(titles(&slots), ["Quick"]);
}

#[test]
fn changes_while_an_item_is_read_have_it_read_once_more() {
    let mut slot = Slot::new("org.example.Item".to_owned(), "/Item".to_owned());
    assert!(slot.begin(false));
    assert!(!slot.begin(true));
    assert!(!slot.begin(false));
    assert_eq!(slot.loaded(Ok(Box::new(entry("Old")))), Some(true));
    assert!(slot.begin(true));
    assert_eq!(slot.loaded(Err("no answer".to_owned())), None);
    assert_eq!(
        slot.entry.map(|entry| entry.item.title).as_deref(),
        Some("Old")
    );
}
