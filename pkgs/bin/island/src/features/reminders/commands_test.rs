use super::*;
use crate::control::{self, Control};

#[test]
fn ctl_routes_the_message_without_splitting_quoted_text() {
    let args = ["remind", "in", "20m", "Check", "the  oven"];
    let owned: Vec<_> = args.iter().map(|word| (*word).to_owned()).collect();
    assert_eq!(
        control::parse(&owned),
        Ok(Control::Feature("reminders", owned))
    );
    assert_eq!(
        parse(&args, 500),
        Ok(Request::Add {
            due_ms: 1_200_500,
            message: "Check the  oven".into()
        })
    );
    assert_eq!(parse(&["remind", "list"], 0), Ok(Request::List));
    assert_eq!(parse(&["remind", "cancel", "3"], 0), Ok(Request::Cancel(3)));
}

#[test]
fn dated_reminders_require_a_message_after_the_clock() {
    let args = ["remind", "at", "2030-05-01", "09:00", "Call", "Sam"];
    assert_eq!(
        parse(&args, 0),
        Ok(Request::Add {
            due_ms: at(&Local, Some("2030-05-01"), "09:00", 0).unwrap(),
            message: "Call Sam".into(),
        })
    );
    assert!(parse(&args[..4], 0).is_err());
}

#[test]
fn invalid_reminders_are_rejected() {
    for value in ["0s", "-5m", "1x", "999999999999999d", "m", "1"] {
        assert!(parse(&["remind", "in", value, "message"], 0).is_err());
    }
    assert!(parse(&["remind", "at", "25:00", "message"], 0).is_err());
    assert!(
        parse(
            &["remind", "at", "2000-01-01", "09:00", "past"],
            1_600_000_000_000
        )
        .is_err()
    );
    assert!(parse(&["remind", "cancel", "0"], 0).is_err());
    assert!(parse(&["remind", "in", "1s", "  "], 0).is_err());
    assert!(parse(&["remind", "in", "1s", &"a".repeat(BODY_MOST + 1)], 0).is_err());
}

#[test]
fn local_clock_rolls_to_tomorrow_and_checks_daylight_saving() {
    let zone = chrono_tz::Europe::Stockholm;
    let instant = |date, time| at(&zone, Some(date), time, 0).unwrap();
    let noon = instant("2026-03-28", "12:00");
    assert_eq!(
        at(&zone, None, "14:30", noon).unwrap(),
        instant("2026-03-28", "14:30")
    );
    assert_eq!(
        at(&zone, None, "12:00", noon).unwrap(),
        instant("2026-03-29", "12:00")
    );
    assert!(at(&zone, None, "02:30", noon).is_err());
    assert!(at(&zone, Some("2026-10-25"), "02:30", noon).is_err());
}
