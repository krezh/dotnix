use std::time::{Instant, SystemTime};

use super::MissedList;
use crate::components::measure::Measure;
use crate::features::notifications::notification::{Expire, Notification};

fn notification(id: u32, body: &str) -> Notification {
    Notification {
        id,
        app: "App".to_owned(),
        summary: "Hello".to_owned(),
        body: body.to_owned(),
        critical: false,
        icon: None,
        image: None,
        lead: None,
        transient: false,
        resident: false,
        expire: Expire::Default,
        actions: Vec::new(),
        received: SystemTime::now(),
        posted: None,
    }
}

#[test]
fn one_replaced_with_longer_text_is_measured_again() {
    let lines = |text: &str, _: f32, _: f32| text.len() / 10 + 1;
    let measure = Measure::new(&lines);
    let mut list = MissedList::default();
    list.sync(&[notification(1, "Short")], false, Instant::now());
    list.measure(&measure);
    let short = list.full_height();
    list.sync(
        &[notification(1, "A good deal longer than before")],
        false,
        Instant::now(),
    );
    assert!(list.measure(&measure));
    assert!(list.full_height() > short);
}

#[test]
fn one_kept_with_the_same_text_is_not_measured_again() {
    let lines = |text: &str, _: f32, _: f32| text.len() / 10 + 1;
    let measure = Measure::new(&lines);
    let mut list = MissedList::default();
    list.sync(&[notification(1, "Short")], false, Instant::now());
    list.measure(&measure);
    list.sync(&[notification(1, "Short")], false, Instant::now());
    assert!(!list.measure(&measure));
}
