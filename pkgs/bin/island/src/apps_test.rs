use std::fs;

use super::{Entry, Known, entry, last_part, parse};

#[test]
fn an_app_installed_or_removed_later_is_noticed() {
    let root = crate::testing::scratch("apps");
    let nested = root.join("wine/Programs");
    fs::create_dir_all(&nested).unwrap();
    let mut known = Known::new(vec![root.clone(), root.join("missing")]);
    let first = known.revision;
    assert_eq!(known.refresh().revision, first);

    for (file, class) in [
        (root.join("new.desktop"), "new"),
        (nested.join("game.desktop"), "game"),
    ] {
        assert_eq!(entry(&known.refresh().entries, class), None);
        fs::write(
            &file,
            format!("[Desktop Entry]\nName=App\nStartupWMClass={class}\n"),
        )
        .unwrap();
        assert!(entry(&known.refresh().entries, class).is_some());
        fs::remove_file(&file).unwrap();
        assert_eq!(entry(&known.refresh().entries, class), None);
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn reads_name_icon_and_class_from_the_desktop_entry_only() {
    let raw = "[Desktop Entry]\nName=Ghostty\nIcon=com.mitchellh.ghostty\nStartupWMClass=com.mitchellh.ghostty\n\n[Desktop Action new-window]\nName=New Window\nIcon=other\n";
    assert_eq!(
        parse(raw),
        Some(Entry {
            name: "Ghostty".to_owned(),
            icon: "com.mitchellh.ghostty".to_owned(),
            class: Some("com.mitchellh.ghostty".to_owned()),
        })
    );
}

#[test]
fn an_entry_without_a_name_is_not_an_app() {
    assert_eq!(parse("[Desktop Entry]\nIcon=thing\n"), None);
}

#[test]
fn takes_the_last_part_of_a_reverse_domain_name() {
    assert_eq!(last_part("dev.zed.Zed"), "Zed");
    assert_eq!(last_part("zen"), "zen");
}
