use std::time::Duration;

use super::{Course, End, Next};

const SOON: Duration = Duration::from_millis(50);
const LONG: Duration = Duration::from_secs(600);
const PLAIN: Next = Next::Again { plain: true };

#[test]
fn one_that_never_locked_gives_way_to_a_plain_one() {
    assert_eq!(Course::default().after(End::Broke, false, SOON), PLAIN);
}

#[test]
fn one_that_worked_for_long_gets_another_go() {
    let mut course = Course::default();
    let again = course.after(End::Broke, true, LONG);
    assert_eq!(again, Next::Again { plain: false });
    assert_eq!(course.after(End::Broke, false, SOON), PLAIN);
}

#[test]
fn one_that_breaks_soon_after_locking_gives_way_for_good() {
    let mut course = Course::default();
    assert_eq!(course.after(End::Broke, true, SOON), PLAIN);
    assert_eq!(course.after(End::Broke, true, LONG), PLAIN);
}

#[test]
fn a_locked_screen_is_never_given_up_on_for_breaking() {
    let mut course = Course::default();
    course.after(End::Broke, true, SOON);
    for _ in 0..100 {
        assert_eq!(course.after(End::Broke, false, SOON), PLAIN);
    }
}

#[test]
fn a_refusal_ends_it_unless_the_screen_is_locked() {
    assert_eq!(
        Course::default().after(End::Refused, false, SOON),
        Next::GiveUp
    );
    let mut course = Course::default();
    course.after(End::Broke, true, SOON);
    assert_eq!(course.after(End::Refused, false, SOON), PLAIN);
}

#[test]
fn a_screen_that_cannot_be_locked_is_tried_a_few_times() {
    let mut course = Course::default();
    let tries = (0..20)
        .take_while(|_| course.after(End::Broke, false, SOON) == PLAIN)
        .count();
    assert_eq!(tries, 5);
}
