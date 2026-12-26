use super::{Asked, Mutex, finished, lock};
use crate::features::bluetooth::{agent::Ask, state::Question};

#[test]
fn completing_another_device_leaves_the_current_pairing_prompt_open() {
    let asked = Mutex::new(Asked::default());
    lock(&asked).current = Some(Ask {
        id: 1,
        device: "/first".into(),
        question: Question::Pair,
    });
    finished(&asked, "/second");
    assert!(lock(&asked).current.is_some());
    finished(&asked, "/first");
    assert!(lock(&asked).current.is_none());
}
