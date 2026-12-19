use super::*;

#[test]
fn cookies_are_never_zero_nor_given_twice() {
    let mut inhibits = Inhibits {
        last: u32::MAX - 1,
        held: Vec::new(),
    };
    let first = inhibits.add(":1.1", "zen", "Playing video");
    let second = inhibits.add(":1.1", "zen", "Playing video");
    let third = inhibits.add(":1.2", "mpv", "Playing");
    assert_eq!(first, u32::MAX);
    assert_eq!(second, 1);
    assert_eq!(third, 2);
}

#[test]
fn letting_go_by_cookie_takes_only_that_one() {
    let mut inhibits = Inhibits::default();
    let first = inhibits.add(":1.1", "zen", "Playing video");
    let second = inhibits.add(":1.1", "zen", "Playing video");
    assert!(inhibits.remove(first));
    assert!(!inhibits.remove(first));
    assert_eq!(inhibits.held().len(), 1);
    assert_eq!(inhibits.held()[0].cookie, second);
}

#[test]
fn an_app_leaving_the_bus_lets_go_of_all_it_asked() {
    let mut inhibits = Inhibits::default();
    inhibits.add(":1.1", "zen", "Playing video");
    inhibits.add(":1.1", "zen", "Playing video");
    inhibits.add(":1.2", "GameMode", "GameMode Activated");
    assert!(inhibits.forget(":1.1"));
    assert!(!inhibits.forget(":1.1"));
    assert_eq!(inhibits.held().len(), 1);
    assert_eq!(inhibits.held()[0].app, "GameMode");
}

#[test]
fn a_restarted_island_keeps_what_apps_still_there_asked() {
    let dir = std::env::temp_dir().join(format!("island-inhibits-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("inhibits.json");
    let mut inhibits = Inhibits::default();
    inhibits.add(":1.1", "zen", "Playing video");
    let game = inhibits.add(":1.2", "GameMode", "GameMode Activated");
    inhibits.save(&path).unwrap();

    let mut restored = Inhibits::load(&path);
    assert!(restored.keep(|owner| owner == ":1.2"));
    assert_eq!(restored.held().len(), 1);
    assert_eq!(restored.held()[0].cookie, game);
    assert_ne!(restored.add(":1.3", "mpv", "Playing"), game);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_missing_or_broken_file_is_nothing_held() {
    let dir = std::env::temp_dir().join(format!("island-inhibits-broken-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("inhibits.json");
    assert_eq!(Inhibits::load(&path), Inhibits::default());
    std::fs::write(&path, "{").unwrap();
    assert_eq!(Inhibits::load(&path), Inhibits::default());
    std::fs::remove_dir_all(dir).unwrap();
}
