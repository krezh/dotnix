use std::time::Duration;

use super::*;
use crate::features::parse_settings;

#[test]
fn the_defaults_are_what_hypridle_did() {
    let steps = Settings::default().steps();
    assert_eq!(
        steps,
        vec![
            (Step::Screensaver, Duration::from_secs(600)),
            (Step::Lock, Duration::from_secs(900)),
            (Step::ScreensOff, Duration::from_secs(1200)),
            (Step::Suspend, Duration::from_secs(1800)),
        ]
    );
    assert_eq!(Settings::default().grace(), Duration::from_secs(3));
}

#[test]
fn zero_leaves_a_step_out_and_the_rest_go_soonest_first() {
    let settings: Settings = parse_settings(
        &toml::from_str::<toml::Value>("screensaver = 0\nlock = 120\nsuspend = 60").unwrap(),
    )
    .unwrap();
    assert_eq!(
        settings.steps(),
        vec![
            (Step::Suspend, Duration::from_secs(60)),
            (Step::Lock, Duration::from_secs(120)),
            (Step::ScreensOff, Duration::from_secs(1200)),
        ]
    );
}

#[test]
fn unknown_settings_are_refused() {
    let value = toml::from_str::<toml::Value>("dpms = 10").unwrap();
    assert!(parse_settings::<Settings>(&value).is_err());
}

#[test]
fn a_negative_grace_is_none() {
    let value = toml::from_str::<toml::Value>("grace = -1").unwrap();
    let settings: Settings = parse_settings(&value).unwrap();
    assert_eq!(settings.grace(), Duration::ZERO);
}
