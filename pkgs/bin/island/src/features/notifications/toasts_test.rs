use std::time::{Duration, Instant, SystemTime};

use super::{ARRIVAL, OPENING, TURN, Toasts};
use crate::{
    components::measure::Measure,
    features::notifications::notification::{Expire, Notification},
};

const FALLBACK: Duration = Duration::from_secs(5);
const FOUR: Expire = Expire::After(Duration::from_secs(4).saturating_sub(ARRIVAL));

fn notification(expire: Expire, critical: bool) -> Notification {
    Notification {
        id: 1,
        app: "App".to_owned(),
        summary: "Hello".to_owned(),
        body: String::new(),
        critical,
        icon: None,
        image: None,
        lead: None,
        transient: false,
        resident: false,
        expire,
        actions: Vec::new(),
        received: SystemTime::now(),
        posted: None,
    }
}

fn shown(notification: Notification) -> (Toasts, Instant) {
    let mut toasts = Toasts::default();
    toasts.show(notification, FALLBACK, Instant::now());
    let start = Instant::now();
    toasts.set_shown(true, Instant::now());
    (toasts, start)
}

#[test]
fn counts_down_pauses_under_the_pointer_and_carries_on() {
    let (mut toasts, start) = shown(notification(FOUR, false));
    let fresh = toasts.cards()[0].countdown().unwrap();
    assert!(fresh.left > 0.99);
    assert_eq!(fresh.running, Some(Duration::from_secs(4)));
    assert_eq!(
        toasts.cards()[0].countdown(),
        Some(fresh),
        "the same on every redraw"
    );

    toasts.set_pointer(true, start + Duration::from_secs(1));
    let paused = toasts.cards()[0].countdown().unwrap();
    assert!(paused.running.is_none());
    assert!((paused.left - 0.75).abs() < 0.01, "{}", paused.left);
    assert!(toasts.expired(start + Duration::from_secs(60)).is_empty());

    let later = start + Duration::from_secs(10);
    toasts.set_pointer(false, later);
    let resumed = toasts.cards()[0].countdown().unwrap();
    assert!((resumed.left - 0.75).abs() < 0.01, "{}", resumed.left);
    let running = resumed.running.unwrap();
    assert!(
        running.abs_diff(Duration::from_secs(3)) < Duration::from_millis(50),
        "{running:?}"
    );
    assert!(resumed.round > paused.round);
    assert!(
        toasts
            .expired(later + running - Duration::from_millis(1))
            .is_empty(),
        "not before the bar empties"
    );
    assert_eq!(
        toasts.expired(later + running).len(),
        1,
        "as the bar empties"
    );
}

#[test]
fn a_card_waiting_behind_ones_that_never_time_out_still_does() {
    let mut toasts = Toasts::default();
    toasts.show(notification(FOUR, false), FALLBACK, Instant::now());
    for id in 2..=4 {
        toasts.show(
            Notification {
                id,
                ..notification(Expire::Default, true)
            },
            FALLBACK,
            Instant::now(),
        );
    }
    let start = Instant::now();
    toasts.set_shown(true, Instant::now());
    let waiting = toasts.cards()[3].id;
    assert_eq!(
        toasts.expired(start + Duration::from_secs(5)),
        vec![waiting]
    );
}

#[test]
fn a_card_shown_under_the_pointer_waits_and_critical_ones_never_count() {
    let mut toasts = Toasts::default();
    toasts.set_pointer(true, Instant::now());
    toasts.show(
        notification(Expire::Default, false),
        FALLBACK,
        Instant::now(),
    );
    toasts.set_shown(true, Instant::now());
    let waiting = toasts.cards()[0].countdown().unwrap();
    assert!(waiting.running.is_none() && waiting.left > 0.99);

    let (critical, _) = shown(notification(Expire::Default, true));
    assert!(critical.cards()[0].countdown().is_none());
}

fn several(count: u32) -> Toasts {
    let mut toasts = Toasts::default();
    toasts.set_shown(true, Instant::now());
    for id in 1..=count {
        toasts.show(
            Notification {
                id,
                ..notification(Expire::Default, false)
            },
            FALLBACK,
            Instant::now(),
        );
    }
    toasts
}

fn running(toasts: &Toasts, notification: u32) -> Option<Duration> {
    toasts
        .cards()
        .iter()
        .find(|card| card.notification.id == notification)?
        .countdown()?
        .running
}

#[test]
fn those_waiting_in_the_count_hold_until_they_come_out() {
    let mut toasts = several(5);
    assert!(running(&toasts, 1).is_none() && running(&toasts, 2).is_none());
    assert!((3..=5).all(|id| running(&toasts, id).is_some()));
    let gone = toasts.expired(Instant::now() + Duration::from_secs(60));
    assert_eq!(gone, [toasts.cards()[0].id], "the topmost first");

    toasts.close(5, Instant::now());
    let left = running(&toasts, 2).unwrap();
    assert!(
        left.abs_diff(FALLBACK + ARRIVAL) < Duration::from_millis(100),
        "with all its time: {left:?}"
    );
    assert!(running(&toasts, 1).is_none());

    toasts.set_pointer(true, Instant::now());
    toasts.set_pointer(false, Instant::now());
    assert!(
        running(&toasts, 1).is_none(),
        "the pointer leaving starts only those out"
    );
}

#[test]
fn only_one_left_to_the_server_shows_longer_the_more_it_says() {
    let four_lines = |_: &str, _: f32, _: f32| 4;
    let time = |expire| {
        let (mut toasts, _) = shown(Notification {
            body: "Long".to_owned(),
            ..notification(expire, false)
        });
        toasts.measure(&Measure::new(&four_lines), Instant::now());
        running(&toasts, 1).unwrap()
    };
    let near = |a: Duration, b: Duration| a.abs_diff(b) < Duration::from_millis(100);
    assert!(near(
        time(Expire::Default),
        FALLBACK + Duration::from_secs(3) + ARRIVAL
    ));
    let asked = Duration::from_millis(700);
    assert!(near(time(Expire::After(asked)), asked + ARRIVAL));
}

#[test]
fn those_that_came_together_go_together_when_none_is_left() {
    let mut toasts = several(3);
    let due = toasts.due().unwrap();
    assert!(toasts.expired(due - Duration::from_millis(1)).is_empty());
    assert_eq!(toasts.expired(due).len(), 3);
}

#[test]
fn those_whose_time_is_up_go_one_after_another_while_others_wait() {
    let mut toasts = several(5);
    let mut now = toasts.due().unwrap();
    for left in [4, 3, 2] {
        let gone = toasts.expired(now);
        assert_eq!(gone, [toasts.cards()[0].id], "the topmost");
        toasts.dismiss(gone[0], Instant::now());
        assert_eq!(toasts.cards().len(), left);
        if let Some(out) = toasts.cards().get(2).map(|card| card.id) {
            toasts.postpone(out, now + FALLBACK, Instant::now());
        }
        assert!(toasts.expired(now).is_empty(), "not all at once");
        now += TURN;
    }
}

fn ids(toasts: &Toasts) -> Vec<u32> {
    let cards = toasts.cards().iter();
    cards.map(|card| card.notification.id).collect()
}

fn come(toasts: &mut Toasts, new: std::ops::RangeInclusive<u32>) {
    for id in new {
        toasts.show(
            Notification {
                id,
                ..notification(Expire::Default, false)
            },
            FALLBACK,
            Instant::now(),
        );
    }
}

#[test]
fn those_that_come_while_others_show_come_in_one_after_another() {
    let mut toasts = several(5);
    assert_eq!(ids(&toasts), [5, 4, 3, 2, 1], "together as they open");
    toasts.opened = Some(Instant::now() - OPENING);

    come(&mut toasts, 6..=8);
    assert_eq!(ids(&toasts), [6, 5, 4, 3, 2, 1]);
    assert!(toasts.live_card_for(8).is_some(), "on its way");
    let turn = toasts.due().unwrap();
    toasts.admit(turn);
    assert_eq!(ids(&toasts), [7, 6, 5, 4, 3, 2, 1]);
    toasts.admit(turn);
    assert_eq!(toasts.cards().len(), 7, "not before its turn");
    toasts.admit(turn + TURN);
    assert_eq!(ids(&toasts), [8, 7, 6, 5, 4, 3, 2, 1]);
}

#[test]
fn of_many_that_come_only_the_newest_pass_through() {
    let mut toasts = several(3);
    toasts.opened = Some(Instant::now() - OPENING);
    come(&mut toasts, 4..=12);
    let mut now = toasts.due().unwrap();
    toasts.admit(now);
    assert_eq!(ids(&toasts)[..3], [10, 4, 3]);
    assert_eq!(toasts.cards().len(), 10, "the others are counted");
    for _ in 0..2 {
        now += TURN;
        toasts.admit(now);
    }
    assert_eq!(ids(&toasts), (1..=12).rev().collect::<Vec<_>>());
}

#[test]
fn those_on_their_way_come_at_once_when_nothing_else_shows() {
    let mut toasts = several(1);
    toasts.opened = Some(Instant::now() - OPENING);
    come(&mut toasts, 2..=4);
    toasts.close(4, Instant::now());
    assert_eq!(ids(&toasts), [2, 1], "one closed on its way never comes");
    toasts.close(1, Instant::now());
    toasts.close(2, Instant::now());
    assert_eq!(ids(&toasts), [3]);
}

#[test]
fn a_critical_one_comes_in_ahead_of_those_on_their_way() {
    let critical = |toasts: &mut Toasts, id| {
        toasts.show(
            Notification {
                id,
                ..notification(Expire::Default, true)
            },
            FALLBACK,
            Instant::now(),
        );
    };
    let mut toasts = several(3);
    toasts.opened = Some(Instant::now() - OPENING);
    come(&mut toasts, 4..=6);
    assert_eq!(ids(&toasts), [4, 3, 2, 1]);
    critical(&mut toasts, 7);
    assert_eq!(ids(&toasts), [7, 4, 3, 2, 1], "at once");
    critical(&mut toasts, 8);
    assert_eq!(ids(&toasts)[0], 7, "after the one before it");

    let mut now = toasts.due().unwrap();
    toasts.admit(now);
    assert_eq!(ids(&toasts), [8, 7, 4, 3, 2, 1]);
    now += TURN;
    toasts.admit(now);
    assert_eq!(ids(&toasts)[..3], [8, 7, 5], "the others below them");
    now += TURN;
    toasts.admit(now);
    assert_eq!(ids(&toasts), (1..=8).rev().collect::<Vec<_>>());
}
