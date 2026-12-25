use super::{
    AfterLoad, Entry, Settings, Slot, TrayItem, finish_load, offers_activate, register_slot,
    visible,
};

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
        Slot::new("org.example.Frozen".to_owned(), "/Item".to_owned(), None),
        Slot::new("org.example.Item".to_owned(), "/Item".to_owned(), None),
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
    let mut slot = Slot::new("org.example.Item".to_owned(), "/Item".to_owned(), None);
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

#[test]
fn a_registered_sender_matches_before_load_and_updates_on_reregister() {
    let mut slots = Vec::new();
    let at = register_slot(&mut slots, "org.example.Item", Some(":1.42".to_owned()));
    assert!(slots[at].is_of(":1.42"));
    assert!(slots[at].is_of("org.example.Item"));
    assert!(!slots[at].is_of(":1.99"));

    assert_eq!(
        register_slot(&mut slots, "org.example.Item", Some(":1.99".to_owned())),
        at
    );
    assert!(slots[at].is_of(":1.99"));
    assert!(slots[at].is_of("org.example.Item"));
    assert!(!slots[at].is_of(":1.42"));
}

#[test]
fn a_slot_whose_first_load_fails_is_dropped_unless_retrying() {
    let mut slots = Vec::new();
    let at = register_slot(&mut slots, "org.example.Item", Some(":1.42".to_owned()));
    let number = slots[at].number;
    assert!(slots[at].begin(true));
    assert!(!slots[at].begin(false));
    assert_eq!(
        finish_load(&mut slots, number, Err("no answer".to_owned())),
        Some(AfterLoad::Again(0, false))
    );
    assert_eq!(slots.len(), 1);

    assert!(slots[0].begin(true));
    assert_eq!(
        finish_load(&mut slots, number, Err("no answer".to_owned())),
        Some(AfterLoad::Dropped(
            "org.example.Item/StatusNotifierItem".to_owned()
        ))
    );
    assert!(slots.is_empty());

    let at = register_slot(&mut slots, "org.example.Item", Some(":1.7".to_owned()));
    let number = slots[at].number;
    assert!(slots[at].begin(true));
    assert_eq!(
        finish_load(&mut slots, number, Ok(Box::new(entry("Kept")))),
        Some(AfterLoad::Done)
    );
    assert!(slots[0].begin(false));
    assert_eq!(
        finish_load(&mut slots, number, Err("no answer".to_owned())),
        Some(AfterLoad::Done)
    );
    assert_eq!(slots.len(), 1);
}
