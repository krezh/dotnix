use chrono::NaiveDate;

use super::*;
use crate::features::clock::events::When;

fn event(title: &str, when: When, alarm: Option<i64>) -> Event {
    Event {
        calendar: 0,
        key: title.to_owned(),
        title: title.to_owned(),
        location: Some("Room 4".to_owned()),
        description: None,
        link: None,
        when,
        alarm,
        tentative: false,
        free: false,
    }
}

const LEAD: Lead = Lead {
    minutes: Some(10),
    use_alarms: true,
};

#[test]
fn own_alarm_wins_and_whole_days_need_one() {
    let review = event("Review", When::Span(10_000, 13_600), None);
    let standup = event("Standup", When::Span(20_000, 21_000), Some(300));
    let day = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
    let eve = event("Eve", When::Days(day, day), None);
    assert_eq!(at(&review, LEAD), Some(10_000 - 600));
    assert_eq!(at(&standup, LEAD), Some(20_000 - 300));
    assert_eq!(at(&eve, LEAD), None);
    let ignoring = Lead {
        use_alarms: false,
        ..LEAD
    };
    assert_eq!(at(&standup, ignoring), Some(20_000 - 600));
}

#[test]
fn off_means_none_at_all() {
    let standup = event("Standup", When::Span(20_000, 21_000), Some(300));
    let off = Lead {
        minutes: None,
        use_alarms: true,
    };
    assert_eq!(at(&standup, off), None);
}

#[test]
fn due_once_in_its_minute() {
    let events = vec![
        event("Review", When::Span(10_000, 13_600), None),
        event("Gym", When::Span(30_000, 33_600), None),
    ];
    assert_eq!(due(&events, LEAD, 9_000, 9_400).len(), 1);
    assert!(due(&events, LEAD, 9_400, 9_460).is_empty());
    assert_eq!(next(&events, LEAD, 9_400), Some(29_400));
}

#[test]
fn says_how_soon_and_where() {
    let calendar = Calendar::default();
    let review = event("Review", When::Span(10_000, 13_600), None);
    let notice = notice(&review, &calendar, "clock", 9_700);
    assert_eq!(notice.title, "Review in 5m");
    assert!(notice.body.ends_with(" · Room 4"));
    assert!(notice.actions.iter().any(|action| action.key == SNOOZE));
    assert!(notice.actions.iter().all(|action| action.key != JOIN));
}
