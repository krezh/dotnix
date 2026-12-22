use std::time::Duration;

use super::{lines, short};
use crate::{
    cli::render,
    features::idle::{
        state::{Awake, By, State},
        step::Step,
    },
};

fn state(awake: Vec<Awake>) -> State {
    State {
        minding: true,
        steps: vec![
            (Step::Screensaver, Duration::from_secs(600)),
            (Step::Lock, Duration::from_secs(900)),
            (Step::ScreensOff, Duration::from_secs(1200)),
            (Step::Suspend, Duration::from_secs(1800)),
        ],
        grace: Duration::from_secs(3),
        awake,
        unheard: None,
    }
}

fn app(who: &str, why: &str) -> Awake {
    Awake {
        who: who.to_owned(),
        why: why.to_owned(),
        by: By::App,
    }
}

#[test]
fn a_reverse_domain_name_shows_as_the_app() {
    assert_eq!(short("com.feralinteractive.GameMode"), "GameMode");
    assert_eq!(short("zen-twilight"), "zen-twilight");
    assert_eq!(short("Firefox 2.0"), "Firefox 2.0");
}

#[test]
fn kept_awake_it_shows_paused_steps_and_who() {
    let shown = render(
        &lines(&state(vec![
            app("com.feralinteractive.GameMode", "GameMode Activated"),
            app("zen-twilight", "Playing video"),
        ])),
        false,
    );
    assert_eq!(
        shown,
        "  Idle  paused — 2 apps keep the screen awake

  When nothing is touched
    10m  Screensaver   ━━━━━━━━━━━━━━━
    15m  Lock          ━━━━━━━━━━━━━━━  3s grace
    20m  Screens off   ━━━━━━━━━━━━━━━
    30m  Suspend       ━━━━━━━━━━━━━━━

  Kept awake by
    ● GameMode       GameMode Activated   app
    ● zen-twilight   Playing video        app"
    );
}

#[test]
fn each_bar_is_as_long_as_its_wait() {
    let lines = lines(&state(Vec::new()));
    let filled: Vec<usize> = lines[3..7]
        .iter()
        .map(|line| {
            line.0
                .iter()
                .filter(|(tone, _)| *tone == crate::cli::Tone::Command)
                .map(|(_, text)| text.chars().filter(|c| *c == '━').count())
                .sum()
        })
        .collect();
    assert_eq!(filled, vec![5, 8, 10, 15]);
}

#[test]
fn with_nothing_holding_it_there_is_no_kept_awake_section() {
    let shown = render(&lines(&state(Vec::new())), false);
    assert!(shown.starts_with("  Idle  watching — nothing keeps the screen awake"));
    assert!(!shown.contains("Kept awake by"));
}

#[test]
fn caffeine_shows_as_island_keeping_it_awake() {
    let caffeine = Awake {
        who: "Caffeine".to_owned(),
        why: "Turned on in island".to_owned(),
        by: By::Island,
    };
    let shown = render(
        &lines(&state(vec![caffeine, app("zen-twilight", "Playing video")])),
        false,
    );
    assert!(shown.starts_with("  Idle  paused — 2 things keep the screen awake"));
    assert!(shown.ends_with(
        "    ● Caffeine       Turned on in island   island
    ● zen-twilight   Playing video         app"
    ));
}
