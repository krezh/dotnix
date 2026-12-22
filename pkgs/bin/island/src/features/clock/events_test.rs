use chrono::{NaiveDate, TimeZone, Utc};

use super::*;

const FEED: &str = "BEGIN:VCALENDAR
BEGIN:VTIMEZONE
TZID:Europe/Stockholm
BEGIN:DAYLIGHT
TZOFFSETFROM:+0100
TZOFFSETTO:+0200
DTSTART:19700329T020000
RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU
END:DAYLIGHT
BEGIN:STANDARD
TZOFFSETFROM:+0200
TZOFFSETTO:+0100
DTSTART:19701025T030000
RRULE:FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU
END:STANDARD
END:VTIMEZONE
BEGIN:VEVENT
UID:standup
SUMMARY:Standup
DTSTART;TZID=Europe/Stockholm:20261130T093000
DTEND;TZID=Europe/Stockholm:20261130T094500
RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH
EXDATE;TZID=Europe/Stockholm:20261202T093000
DESCRIPTION:Join at https://meet.example.com/abc-defg\\, then say hi
BEGIN:VALARM
ACTION:DISPLAY
TRIGGER:-PT10M
END:VALARM
END:VEVENT
BEGIN:VEVENT
UID:standup
RECURRENCE-ID;TZID=Europe/Stockholm:20261203T093000
SUMMARY:Standup (moved)
DTSTART;TZID=Europe/Stockholm:20261203T110000
DTEND;TZID=Europe/Stockholm:20261203T111500
END:VEVENT
BEGIN:VEVENT
UID:christmas
SUMMARY:Christmas Eve
DTSTART;VALUE=DATE:20261224
DTEND;VALUE=DATE:20261225
END:VEVENT
BEGIN:VEVENT
UID:gone
SUMMARY:Called off
STATUS:CANCELLED
DTSTART:20261201T120000Z
END:VEVENT
END:VCALENDAR";

fn window() -> Window {
    Window {
        from: Utc
            .with_ymd_and_hms(2026, 11, 30, 0, 0, 0)
            .unwrap()
            .timestamp(),
        to: Utc
            .with_ymd_and_hms(2026, 12, 31, 0, 0, 0)
            .unwrap()
            .timestamp(),
    }
}

fn all() -> Vec<Occurrence> {
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 13, 35, 0).unwrap();
    let mut all = occurrences(FEED, window(), now).unwrap();
    all.sort_by_key(|each| match each.when {
        When::Span(from, _) => from,
        When::Days(first, _) => first.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp(),
    });
    all
}

#[test]
fn lays_out_repeats_without_excluded_and_with_moved_times() {
    let all = all();
    let standups: Vec<&Occurrence> = all.iter().filter(|each| each.uid == "standup").collect();
    let starts: Vec<String> = standups
        .iter()
        .map(|each| match each.when {
            When::Span(from, _) => Utc
                .timestamp_opt(from, 0)
                .unwrap()
                .format("%m-%d %H:%M")
                .to_string(),
            When::Days(..) => unreachable!(),
        })
        .collect();
    assert_eq!(
        &starts[..4],
        ["11-30 08:30", "12-01 08:30", "12-03 10:00", "12-07 08:30"]
    );
    assert_eq!(standups[2].title, "Standup (moved)");
    assert_eq!(standups[0].alarm, Some(600));
    assert_eq!(
        standups[0].link.as_deref(),
        Some("https://meet.example.com/abc-defg")
    );
    match standups[0].when {
        When::Span(from, to) => assert_eq!(to - from, 15 * 60),
        When::Days(..) => unreachable!(),
    }
}

#[test]
fn whole_days_and_cancelled_events() {
    let all = all();
    let christmas = all.iter().find(|each| each.uid == "christmas").unwrap();
    let eve = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
    assert_eq!(christmas.when, When::Days(eve, eve));
    assert!(all.iter().all(|each| each.uid != "gone"));
}

#[test]
fn reads_alarm_lengths() {
    assert_eq!(duration("-PT15M"), Some(-900));
    assert_eq!(duration("P1DT2H"), Some(26 * 3_600));
    assert_eq!(duration("P2W"), Some(14 * 86_400));
    assert_eq!(duration("PT"), None);
}

#[test]
fn a_zone_it_does_not_know_is_this_machines() {
    let feed = "BEGIN:VCALENDAR
BEGIN:VEVENT
UID:windows
SUMMARY:Outlook meeting
DTSTART;TZID=W. Europe Standard Time:20261201T100000
DTEND;TZID=W. Europe Standard Time:20261201T110000
END:VEVENT
END:VCALENDAR";
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 13, 35, 0).unwrap();
    let all = occurrences(feed, window(), now).unwrap();
    let wall = NaiveDate::from_ymd_opt(2026, 12, 1)
        .unwrap()
        .and_hms_opt(10, 0, 0)
        .unwrap();
    assert_eq!(
        all[0].when,
        When::Span(local_instant(wall), local_instant(wall) + 3_600)
    );
}

#[test]
fn frequent_repeats_show_around_now() {
    let feed = "BEGIN:VCALENDAR
BEGIN:VEVENT
UID:hourly
SUMMARY:Check in
DTSTART:20240101T000000Z
DTEND:20240101T001500Z
RRULE:FREQ=HOURLY
END:VEVENT
END:VCALENDAR";
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 13, 35, 0).unwrap();
    let wide = Window {
        from: now.timestamp() - 400 * 86_400,
        to: now.timestamp() + 760 * 86_400,
    };
    let all = occurrences(feed, wide, now).unwrap();
    let today =
        |at: &i64| (now.timestamp() - 12 * 3_600..now.timestamp() + 12 * 3_600).contains(at);
    let starts: Vec<i64> = all
        .iter()
        .filter_map(|each| match each.when {
            When::Span(from, _) => Some(from),
            When::Days(..) => None,
        })
        .collect();
    assert_eq!(starts.iter().filter(|at| today(at)).count(), 24);
}

#[test]
fn takes_tags_out_of_descriptions() {
    assert_eq!(
        plain("Agenda:<br>1. <b>Plan</b><br/>2. Review &amp; ship"),
        "Agenda:\n1. Plan\n2. Review & ship"
    );
    assert_eq!(
        plain("Team&#8217;s sync &mdash; 10&#x2013;11 &amp;#8217; &apos;ok&apos; &unknown;"),
        "Team’s sync &mdash; 10–11 &#8217; 'ok' &unknown;"
    );
    assert_eq!(
        plain("Broken &#99999999; and &#x; and &tail"),
        "Broken &#99999999; and &#x; and &tail"
    );
}

#[test]
fn reads_conference_links_and_tentative_free_flags() {
    let feed = "BEGIN:VCALENDAR
BEGIN:VEVENT
UID:rfc-conf
SUMMARY:Design sync
DTSTART:20261201T100000Z
DTEND:20261201T110000Z
CONFERENCE;VALUE=URI;FEATURE=VIDEO:https://meet.example.com/design
STATUS:TENTATIVE
TRANSP:TRANSPARENT
END:VEVENT
BEGIN:VEVENT
UID:teams
SUMMARY:Teams call
DTSTART:20261202T100000Z
DTEND:20261202T110000Z
CONFERENCE;VALUE=URI:tel:+123456789
X-MICROSOFT-SKYPETEAMSMEETINGURL:https://teams.microsoft.com/l/meetup-join/abc
END:VEVENT
END:VCALENDAR";
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 13, 35, 0).unwrap();
    let all = occurrences(feed, window(), now).unwrap();
    let conf = all.iter().find(|each| each.uid == "rfc-conf").unwrap();
    assert_eq!(
        conf.link.as_deref(),
        Some("https://meet.example.com/design")
    );
    assert!(conf.tentative);
    assert!(conf.free);

    let teams = all.iter().find(|each| each.uid == "teams").unwrap();
    assert_eq!(
        teams.link.as_deref(),
        Some("https://teams.microsoft.com/l/meetup-join/abc")
    );
    assert!(!teams.tentative);
    assert!(!teams.free);
}
