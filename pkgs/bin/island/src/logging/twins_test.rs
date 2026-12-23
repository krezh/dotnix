use super::*;

pub fn entry(level: &str, module: &str, message: &str) -> Entry {
    Entry {
        time: 1_000_000,
        level: level.to_owned(),
        module: module.to_owned(),
        message: message.to_owned(),
        fields: Vec::new(),
        pid: 1,
        run: None,
    }
}

#[test]
fn what_both_tell_of_shows_once_whichever_is_first() {
    for (first, second) in [(From::Island, From::Journal), (From::Journal, From::Island)] {
        let mut twins = Twins::default();
        let mut later = entry("INFO", "launch", "launched");
        later.time += 300;
        assert!(twins.is_new(first, &entry("INFO", "launch", "launched")));
        assert!(!twins.is_new(second, &later));
        assert!(twins.is_new(second, &later));
    }
}

#[test]
fn a_repeat_from_the_same_side_is_an_entry_of_its_own() {
    let mut twins = Twins::default();
    let entry = entry("INFO", "launch", "launched");
    assert!(twins.is_new(From::Island, &entry));
    assert!(twins.is_new(From::Island, &entry));
    assert!(!twins.is_new(From::Journal, &entry));
    assert!(!twins.is_new(From::Journal, &entry));
}

#[test]
fn another_process_saying_the_same_is_not_a_twin() {
    let mut twins = Twins::default();
    let mut other = entry("INFO", "lock::app", "locked");
    assert!(twins.is_new(From::Island, &other));
    other.pid = 2;
    assert!(twins.is_new(From::Journal, &other));
}
