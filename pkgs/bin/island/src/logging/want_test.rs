use super::*;
use crate::{
    cli::LEVELS,
    logging::{twins::tests::entry, words},
};

fn want(line: &str) -> Want {
    let words: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
    let mut want = Want::default();
    want.add(words::read(&words, LEVELS).unwrap());
    want
}

#[test]
fn only_the_named_modules_show_each_at_its_level() {
    let want = want("audio=debug,tray warn");
    assert!(want.wants(&entry("DEBUG", "audio::pulse", "a")));
    assert!(!want.wants(&entry("TRACE", "audio::pulse", "a")));
    assert!(want.wants(&entry("WARN", "tray::sni", "a")));
    assert!(!want.wants(&entry("INFO", "tray::sni", "a")));
    assert!(!want.wants(&entry("ERROR", "launch", "a")));
}

#[test]
fn watching_a_module_raises_only_that_one() {
    let raises = want("audio=debug tray").raises();
    assert_eq!(
        raises.into_iter().collect::<Vec<_>>(),
        [("audio".to_owned(), "debug".to_owned())]
    );
    assert_eq!(
        want("debug").raises().into_iter().collect::<Vec<_>>(),
        [("island".to_owned(), "debug".to_owned())]
    );
    assert!(want("").raises().is_empty());
}

#[test]
fn searching_looks_in_the_message_and_its_details() {
    let mut want = want("");
    let mut found = entry("INFO", "launch", "launched");
    found.fields.push(("app".to_owned(), "Zen".to_owned()));
    want.text = Some("app=zen".to_owned());
    assert!(want.wants(&found));
    want.text = Some("LAUNCHED".to_owned());
    assert!(want.wants(&found));
    want.text = Some("gotify".to_owned());
    assert!(!want.wants(&found));
}

#[test]
fn hyphenated_feature_names_watch_and_raise_the_module() {
    for line in ["which-key=debug", "which_key=debug"] {
        let want = want(line);
        assert!(want.wants(&entry("DEBUG", "which_key::panel", "a")));
        assert_eq!(
            want.raises().into_iter().collect::<Vec<_>>(),
            [("which_key".to_owned(), "debug".to_owned())]
        );
    }
}
