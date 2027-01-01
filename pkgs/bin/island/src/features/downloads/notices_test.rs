use super::*;
use crate::{features::downloads::state::reason, markdown};

fn told(stage: Stage) -> Option<Notice> {
    let link = "https://h.org/*my*_file_(1).iso".to_owned();
    let mut entry = Entry::new(1, link, "/d".into());
    entry.shown.total = 74 * 1024 * 1024;
    entry.shown.stage = stage;
    notice(&entry)
}

fn labels(notice: &Notice) -> Vec<(&str, bool)> {
    notice
        .actions
        .iter()
        .filter(|action| action.key != DEFAULT)
        .map(|action| (action.label.as_str(), action.main))
        .collect()
}

#[test]
fn a_finished_one_offers_its_file() {
    let notice = told(Stage::Finished { at: 0, gone: false }).unwrap();
    assert_eq!(notice.app, "Downloaded");
    assert_eq!(notice.detail.as_deref(), Some("74 MB"));
    assert_eq!(
        markdown::parse(&notice.title).text,
        "*my*_file_(1).iso",
        "no mark in a name is taken for styling"
    );
    assert_eq!(labels(&notice), [("Open", true), ("Show in folder", false)]);
}

#[test]
fn a_failed_one_offers_another_try_and_does_nothing_when_clicked() {
    let notice = told(Stage::Failed(reason(6, ""))).unwrap();
    assert_eq!(notice.app, "Cannot download: the connection was lost");
    assert_eq!(labels(&notice), [("Try again", false)]);
    assert!(notice.actions.iter().all(|action| action.key != DEFAULT));
}

#[test]
fn one_still_running_says_nothing() {
    assert!(told(Stage::Active).is_none());
}
