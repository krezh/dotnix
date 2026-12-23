use std::fs;

use super::Told;
use crate::testing::scratch;

#[test]
fn a_failure_is_told_once_until_it_is_over() {
    let dir = scratch("told");
    let path = dir.join("state/failures.json");
    let mut told = Told::open(Some(path.clone()));
    assert!(told.is_news("claude", "expired"));
    assert!(!told.is_news("claude", "expired"));
    assert!(told.is_news("agy", "expired"));

    let mut later = Told::open(Some(path));
    assert!(!later.is_news("claude", "expired"));
    assert!(later.is_news("claude", "refused"));
    later.forget("claude");
    assert!(later.is_news("claude", "refused"));
    fs::remove_dir_all(dir).unwrap();
}
