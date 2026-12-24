use std::{thread, time::Duration};

use super::*;

#[test]
fn watchers_beside_each_other_are_counted_apart() {
    let one = Watchers::default();
    let other = one.beside();
    let watching = other.watch(|| {});
    assert!(!one.watching());
    assert!(other.watching());
    drop(watching);
    assert!(!other.watching());
}

#[test]
fn either_of_two_ends_the_wait() {
    let one = Watchers::default();
    let other = one.beside();
    let waiting = thread::spawn({
        let (one, other) = (one.clone(), other.clone());
        move || one.wait_either(&other)
    });
    thread::sleep(Duration::from_millis(20));
    let _watching = other.watch(|| {});
    waiting.join().unwrap();
}
