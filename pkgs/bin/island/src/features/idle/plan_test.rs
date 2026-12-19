use std::time::Duration;

use super::*;
use crate::features::idle::state::By;

fn steps() -> Vec<(Step, Duration)> {
    vec![
        (Step::Screensaver, Duration::from_secs(600)),
        (Step::Lock, Duration::from_secs(900)),
        (Step::ScreensOff, Duration::from_secs(1200)),
        (Step::Suspend, Duration::from_secs(1800)),
    ]
}

fn app(who: &str) -> Awake {
    Awake {
        who: who.to_owned(),
        why: "Playing video".to_owned(),
        by: By::App,
    }
}

fn game() -> Awake {
    Awake {
        who: "GameMode".to_owned(),
        why: "Game running".to_owned(),
        by: By::System,
    }
}

#[test]
fn it_waits_for_every_step_from_the_start() {
    let plan = Plan::new(steps());
    assert_eq!(plan.start(), vec![Do::Arm(steps())]);
}

#[test]
fn each_step_is_taken_as_its_wait_ends() {
    let mut plan = Plan::new(steps());
    assert_eq!(
        plan.hear(Heard::Idled(Step::Screensaver)),
        vec![Do::Take(Step::Screensaver)]
    );
    assert_eq!(
        plan.hear(Heard::Idled(Step::Lock)),
        vec![Do::Take(Step::Lock)]
    );
    assert_eq!(
        plan.hear(Heard::Idled(Step::Suspend)),
        vec![Do::Take(Step::Suspend)]
    );
}

#[test]
fn the_screens_come_back_on_the_first_touch() {
    let mut plan = Plan::new(steps());
    assert_eq!(
        plan.hear(Heard::Idled(Step::ScreensOff)),
        vec![Do::Take(Step::ScreensOff), Do::WatchTouch]
    );
    assert_eq!(plan.hear(Heard::Touched), vec![Do::ScreensOn]);
    assert_eq!(plan.hear(Heard::Resumed(Step::ScreensOff)), vec![]);
}

#[test]
fn a_touch_with_the_screens_on_changes_nothing() {
    let mut plan = Plan::new(steps());
    assert_eq!(plan.hear(Heard::Resumed(Step::Screensaver)), vec![]);
    assert_eq!(plan.hear(Heard::Touched), vec![]);
}

#[test]
fn an_app_keeping_it_awake_stops_the_waits_and_its_end_starts_them_afresh() {
    let mut plan = Plan::new(steps());
    assert_eq!(plan.hear(Heard::Apps(vec![app("zen")])), vec![Do::Disarm]);
    assert!(plan.kept_awake());
    assert_eq!(plan.hear(Heard::Idled(Step::Lock)), vec![]);
    assert_eq!(
        plan.hear(Heard::Apps(vec![app("zen"), app("mpv")])),
        vec![]
    );
    assert_eq!(plan.hear(Heard::Apps(vec![])), vec![Do::Arm(steps())]);
}

#[test]
fn apps_and_the_system_both_have_to_let_go() {
    let mut plan = Plan::new(steps());
    assert_eq!(plan.hear(Heard::System(vec![game()])), vec![Do::Disarm]);
    assert_eq!(plan.hear(Heard::Apps(vec![app("zen")])), vec![]);
    assert_eq!(plan.hear(Heard::System(vec![])), vec![]);
    assert_eq!(plan.awake(), vec![app("zen")]);
    assert_eq!(plan.hear(Heard::Apps(vec![])), vec![Do::Arm(steps())]);
}

#[test]
fn kept_awake_from_the_start_waits_for_nothing() {
    let mut plan = Plan::new(steps());
    plan.hear(Heard::System(vec![game()]));
    assert_eq!(plan.start(), vec![]);
}

#[test]
fn asked_to_lock_it_locks_even_while_kept_awake() {
    let mut plan = Plan::new(steps());
    plan.hear(Heard::Apps(vec![app("zen")]));
    assert_eq!(plan.hear(Heard::LockAsked), vec![Do::Lock]);
}

#[test]
fn waking_turns_the_screens_on() {
    let mut plan = Plan::new(steps());
    plan.hear(Heard::Idled(Step::ScreensOff));
    assert_eq!(plan.hear(Heard::Woke), vec![Do::ScreensOn]);
    assert_eq!(plan.hear(Heard::Touched), vec![]);
}

#[test]
fn caffeine_keeps_it_awake_and_is_shown_first() {
    let caffeine = Awake {
        who: "Caffeine".to_owned(),
        why: "Turned on in island".to_owned(),
        by: By::Island,
    };
    let mut plan = Plan::new(steps());
    assert_eq!(plan.hear(Heard::Apps(vec![app("zen")])), vec![Do::Disarm]);
    assert_eq!(plan.hear(Heard::Island(vec![caffeine.clone()])), vec![]);
    assert_eq!(plan.awake(), vec![caffeine, app("zen")]);
    assert_eq!(plan.hear(Heard::Apps(Vec::new())), vec![]);
    assert_eq!(plan.hear(Heard::Island(Vec::new())), vec![Do::Arm(steps())]);
}
