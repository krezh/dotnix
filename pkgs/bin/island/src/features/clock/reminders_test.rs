use super::*;
use std::sync::Arc;

use crate::features::clock::{
    about::About, alarms::Alarm, links::Links, people::Reply, testing::plain,
};

fn event(title: &str, when: When, triggers: &[Trigger]) -> Event {
    Event {
        location: Some("Room 4".to_owned()),
        alarms: triggers
            .iter()
            .map(|trigger| Alarm {
                trigger: *trigger,
                description: None,
            })
            .collect(),
        ..plain(title, when)
    }
}

fn leads(before: &[u32]) -> Leads {
    Leads {
        before: Some(before.to_vec()),
        all_day: Vec::new(),
        use_alarms: true,
    }
}

fn day(day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, day).unwrap()
}

fn local(date: NaiveDate, hour: u32) -> i64 {
    Zone::Here.instant(date.and_hms_opt(hour, 0, 0).unwrap())
}

const SPAN: When = When::Span(20_000, 21_000);

#[test]
fn every_time_set_and_every_own_alarm() {
    let review = event("Review", SPAN, &[]);
    assert_eq!(times(&review, &leads(&[10, 60])), [16_400, 19_400]);
    let own = [
        Trigger::Start(-300),
        Trigger::End(-60),
        Trigger::At(5_000),
        Trigger::At(19_700),
    ];
    let standup = event("Standup", SPAN, &own);
    assert_eq!(times(&standup, &leads(&[10])), [5_000, 19_700, 20_940]);
    let ignoring = Leads {
        use_alarms: false,
        ..leads(&[10])
    };
    assert_eq!(times(&standup, &ignoring), [19_400]);
    let silent = event("Silent", SPAN, &[Trigger::Never]);
    assert!(times(&silent, &leads(&[10])).is_empty());
}

#[test]
fn whole_days_go_by_the_clock() {
    let eve = event("Eve", When::Days(day(24), day(25)), &[]);
    assert!(times(&eve, &leads(&[10])).is_empty());
    let at = |days_before, hour| AllDay {
        days_before,
        at: NaiveTime::from_hms_opt(hour, 0, 0).unwrap(),
    };
    let leads = Leads {
        all_day: vec![at(0, 8), at(1, 9)],
        ..leads(&[10])
    };
    assert_eq!(times(&eve, &leads), [local(day(23), 9), local(day(24), 8)]);
    let own = event("Eve", eve.when.clone(), &[Trigger::Start(-3_600)]);
    assert_eq!(times(&own, &leads), [local(day(24), 0) - 3_600]);
}

#[test]
fn none_when_off_or_declined() {
    let mut standup = event("Standup", SPAN, &[Trigger::Start(-300)]);
    let off = Leads {
        before: None,
        ..leads(&[])
    };
    assert!(times(&standup, &off).is_empty());
    standup.reply = Some(Reply::Declined);
    assert!(times(&standup, &leads(&[10])).is_empty());
}

#[test]
fn each_goes_off_on_its_own_and_missed_ones_as_one() {
    let events = vec![
        event("Review", SPAN, &[]),
        event("Gym", When::Span(30_000, 33_600), &[]),
    ];
    let leads = [leads(&[10, 60])];
    let at = |after, upto| -> Vec<i64> {
        let due = due(&events, &leads, after, upto);
        due.iter().map(|reminder| reminder.at).collect()
    };
    assert_eq!(at(16_000, 16_400), [16_400]);
    assert!(at(16_400, 16_460).is_empty());
    assert_eq!(at(19_000, 19_400), [19_400]);
    assert_eq!(at(16_000, 19_500), [19_400]);
    assert_eq!(next(&events, &leads, 16_400), Some(19_400));
    assert_eq!(next(&events, &leads, 19_400), Some(26_400));
}

#[test]
fn one_heard_of_late_still_goes_until_its_event_starts() {
    let events = vec![event("Review", SPAN, &[])];
    let leads = [leads(&[10, 60])];
    let at = |upto| -> Vec<i64> {
        let late = late(&events, &leads, upto);
        late.iter().map(|reminder| reminder.at).collect()
    };
    assert!(at(16_000).is_empty());
    assert_eq!(at(17_000), [16_400]);
    assert_eq!(at(19_999), [19_400]);
    assert!(at(20_000).is_empty());
}

#[test]
fn a_key_finds_its_reminder() {
    let events = vec![event("a@example.com|20000", SPAN, &[])];
    let [first, second] = [16_400, 19_400].map(|at| Reminder {
        event: &events[0],
        at,
    });
    assert_ne!(first.key(), second.key());
    assert_eq!(Reminder::find(&events, &second.key()), Some(second));
    assert_eq!(Reminder::find(&[], &second.key()), None);
}

#[test]
fn snoozed_ones_go_once_the_event_is_over() {
    let review = event("Review", SPAN, &[]);
    let at = |at| Reminder { event: &review, at };
    assert!(at(19_400).stands(20_500));
    assert!(!at(19_400).stands(21_000));
    assert!(at(21_000).stands(21_300));
}

#[test]
fn says_how_soon_and_where() {
    let calendar = Calendar {
        snoozes: vec![5, 60],
        ..Calendar::default()
    };
    let mut review = event("Review", SPAN, &[]);
    review.about = Arc::new(About {
        links: Links {
            others: vec!["https://example.com/agenda".to_owned()],
            ..Links::default()
        },
        ..About::default()
    });
    let reminder = Reminder {
        event: &review,
        at: 19_700,
    };
    let given = notice(&reminder, &calendar, "clock", 19_700);
    assert_eq!(given.title, "Review in 5m");
    assert!(given.body.ends_with(" · Room 4"));
    let labels: Vec<&str> = given
        .actions
        .iter()
        .map(|each| each.label.as_str())
        .collect();
    assert_eq!(labels, ["Open", "Maps", "Snooze 5m", "Snooze 1h"]);
    assert_eq!(snooze(&given.actions[3].key), Some(3_600));
    assert_eq!(snooze(MAPS), None);
    let (panel, view) = given.actions[0].opens.clone().unwrap();
    assert_eq!(panel, PANEL);
    assert!(view.ends_with(":Review"));
    assert_eq!(soon(&review, 20_100), "now");
    assert_eq!(soon(&review, 21_000), "ended");
}

#[test]
fn says_which_day_whole_days_are() {
    let eve = event("Eve", When::Days(day(24), day(25)), &[]);
    let said = [21, 23, 24, 25, 26].map(|on| soon(&eve, local(day(on), 9)));
    assert_eq!(said, ["in 3d", "tomorrow", "today", "now", "ended"]);
}

#[test]
fn each_calendar_goes_by_its_own() {
    let mut birthday = event("Birthday", SPAN, &[Trigger::Start(-300)]);
    birthday.calendar = 1;
    let events = vec![event("Review", SPAN, &[]), birthday];
    let muted = Leads {
        before: None,
        ..leads(&[])
    };
    let leads = [leads(&[10]), muted];
    let due = due(&events, &leads, 0, 30_000);
    let titles: Vec<&str> = due.iter().map(|each| each.event.title.as_str()).collect();
    assert_eq!(titles, ["Review"]);
    assert_eq!(next(&events[1..], &leads, 0), None);
}

#[test]
fn times_picked_are_kept_in_order_and_none_is_the_default() {
    let one = Remind::Default.toggled(60);
    assert_eq!(one, Remind::Before(vec![60]));
    let two = one.toggled(5);
    assert_eq!(two, Remind::Before(vec![5, 60]));
    assert_eq!(two.toggled(60).toggled(5), Remind::Default);
    assert_eq!(Remind::Off.toggled(10), Remind::Before(vec![10]));
}

#[test]
fn reminders_read_back_as_written() {
    for remind in [Remind::Off, Remind::Before(vec![5, 1_440])] {
        assert_eq!(Remind::read(&remind.written().unwrap()), remind);
    }
    assert_eq!(Remind::Default.written(), None);
    // As one time was kept before there could be several.
    assert_eq!(Remind::read("15"), Remind::Before(vec![15]));
    assert_eq!(Remind::read("soon"), Remind::Default);
}
