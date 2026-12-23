use super::{better, reaches};

const CONNECTING: u32 = 40;
const LOCAL: u32 = 50;
const SITE: u32 = 60;
const GLOBAL: u32 = 70;

#[test]
fn only_a_network_that_leads_somewhere_counts() {
    assert!(!reaches(10));
    assert!(!reaches(CONNECTING));
    assert!(!reaches(LOCAL));
    assert!(reaches(SITE));
    assert!(reaches(GLOBAL));
    assert!(reaches(0));
}

#[test]
fn coming_back_is_told_once_it_is_better_than_before() {
    assert!(better(CONNECTING, GLOBAL));
    assert!(better(SITE, GLOBAL));
    assert!(!better(GLOBAL, GLOBAL));
    assert!(!better(GLOBAL, SITE));
    assert!(!better(GLOBAL, CONNECTING));
    assert!(!better(0, GLOBAL));
}
