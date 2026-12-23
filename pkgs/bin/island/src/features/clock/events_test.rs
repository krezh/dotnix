use chrono::{NaiveDate, TimeZone, Utc};

use super::{read as read_feed, *};
use crate::features::clock::{cadence::Cadence, testing, zones::Zone};

fn occurrences(text: &str, window: Window, now: DateTime<Utc>) -> Result<Vec<Occurrence>, String> {
    read_feed(text, window, now).map(|(_, all)| all)
}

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
    let alarms = [Alarm {
        trigger: alarms::Trigger::Start(-600),
        description: None,
    }];
    assert_eq!(*standups[0].alarms, alarms);
    assert!(standups[2].alarms.is_empty());
    assert_eq!(
        standups[0].about.links.meeting().map(String::as_str),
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

/// A repeating event in `zone`, with one time left out and one moved.
fn repeating(zone: &str, block: &str) -> Vec<Occurrence> {
    let feed = format!(
        "BEGIN:VCALENDAR
{block}BEGIN:VEVENT
UID:sync
SUMMARY:Sync
DTSTART;TZID={zone}:20261019T100000
DTEND;TZID={zone}:20261019T110000
RRULE:FREQ=WEEKLY;UNTIL=20261221T090000Z
EXDATE;TZID={zone}:20261207T100000
END:VEVENT
BEGIN:VEVENT
UID:sync
RECURRENCE-ID;TZID={zone}:20261214T100000
SUMMARY:Sync (moved)
DTSTART;TZID={zone}:20261215T100000
DTEND;TZID={zone}:20261215T110000
END:VEVENT
END:VCALENDAR"
    );
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 13, 35, 0).unwrap();
    let mut all = occurrences(&feed, window(), now).unwrap();
    all.sort_by_key(|each| match each.when {
        When::Span(from, _) => from,
        When::Days(..) => unreachable!(),
    });
    all
}

fn starts(all: &[Occurrence]) -> Vec<i64> {
    all.iter()
        .map(|each| match each.when {
            When::Span(from, _) => from,
            When::Days(..) => unreachable!(),
        })
        .collect()
}

#[test]
fn lays_out_repeats_in_windows_zones_and_described_ones() {
    let at = |day| {
        Utc.with_ymd_and_hms(2026, 12, day, 9, 0, 0)
            .unwrap()
            .timestamp()
    };
    let expected = [at(1) - 86_400, at(15), at(21)];
    let windows = repeating("W. Europe Standard Time", "");
    assert_eq!(starts(&windows), expected);
    assert_eq!(windows[1].title, "Sync (moved)");
    let described = repeating(
        "Office",
        "BEGIN:VTIMEZONE
TZID:Office
BEGIN:STANDARD
DTSTART:16010101T030000
TZOFFSETFROM:+0200
TZOFFSETTO:+0100
RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=10
END:STANDARD
BEGIN:DAYLIGHT
DTSTART:16010101T020000
TZOFFSETFROM:+0100
TZOFFSETTO:+0200
RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=3
END:DAYLIGHT
END:VTIMEZONE
",
    );
    assert_eq!(starts(&described), expected);
}

#[test]
fn a_zone_nothing_describes_is_this_machines() {
    let all = repeating("Nowhere", "");
    let wall = NaiveDate::from_ymd_opt(2026, 11, 30)
        .unwrap()
        .and_hms_opt(10, 0, 0)
        .unwrap();
    let first = Zone::Here.instant(wall);
    assert_eq!(all[0].when, When::Span(first, first + 3_600));
    // The rule ends at 09:00 UTC on the last day, before or after 10:00 here.
    assert!(all.len() >= 2);
    assert!(all.iter().all(|each| each.zone.is_none()));
}

#[test]
fn keeps_the_zone_when_clocks_there_differ() {
    // No machine is at both.
    let zones = ["Tokyo Standard Time", "Hawaiian Standard Time"];
    let kept: Vec<bool> = zones
        .iter()
        .map(|zone| {
            let all = repeating(zone, "");
            let When::Span(from, _) = all[0].when else {
                unreachable!()
            };
            let iana = Zones::read(&Feed::new(), 0).get(zone);
            let differs = iana.wall(from) != Zone::Here.wall(from);
            assert_eq!(all[0].zone.is_some(), differs);
            differs
        })
        .collect();
    assert!(kept.contains(&true));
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
fn keeps_the_addresses_of_links() {
    assert_eq!(
        plain("See <a href=\"https://example.com/a?b=1&amp;c=2\">the notes</a>."),
        "See the notes (https://example.com/a?b=1&c=2)."
    );
    assert_eq!(
        plain("<a href='https://example.com'>https://example.com</a>"),
        "https://example.com"
    );
    assert_eq!(plain("<a href=\"#top\">Top</a>"), "Top");
}

#[test]
fn keeps_addresses_in_angle_brackets() {
    let teams = "Join the meeting now<https://teams.microsoft.com/l/meetup-join/1>";
    assert_eq!(plain(teams), teams);
    let links = crate::features::clock::links::find(&plain(teams));
    assert_eq!(links[0].1, "https://teams.microsoft.com/l/meetup-join/1");
    assert_eq!(
        plain("Ask <anna@example.com> if a < b and <b>c</b> > d"),
        "Ask <anna@example.com> if a < b and c > d"
    );
}

#[test]
fn a_web_page_is_not_quoted_back() {
    let page = format!("<!doctype html><p>{}</p>", "secret ".repeat(500));
    assert_eq!(super::parse(&page).err().unwrap(), "it is not a calendar");
    let bad = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nsecret words\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let error = super::parse(bad).err().unwrap();
    assert!(!error.contains("secret"), "{error}");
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
        conf.about.links.meeting().map(String::as_str),
        Some("https://meet.example.com/design")
    );
    assert!(conf.tentative);
    assert!(conf.free);

    let teams = all.iter().find(|each| each.uid == "teams").unwrap();
    assert_eq!(
        teams.about.links.meeting().map(String::as_str),
        Some("https://teams.microsoft.com/l/meetup-join/abc")
    );
    assert!(!teams.tentative);
    assert!(!teams.free);
}

fn read(lines: &str) -> Vec<Occurrence> {
    let feed = testing::feed(lines);
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 13, 35, 0).unwrap();
    let mut all = occurrences(&feed, window(), now).unwrap();
    all.sort_by_key(|each| match each.when {
        When::Span(from, _) => from,
        When::Days(first, _) => first.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp(),
    });
    all
}

fn days(all: &[Occurrence]) -> Vec<u32> {
    use chrono::Datelike;
    all.iter()
        .map(|each| match each.when {
            When::Span(from, _) => Utc.timestamp_opt(from, 0).unwrap().day(),
            When::Days(first, _) => first.day(),
        })
        .collect()
}

#[test]
fn adds_extra_dates_and_leaves_out_whole_days() {
    let all = read(
        "SUMMARY:Class
DTSTART;TZID=Europe/Stockholm:20261201T100000
RRULE:FREQ=WEEKLY;COUNT=3
RDATE;TZID=Europe/Stockholm:20261203T100000,20261208T100000
RDATE;VALUE=PERIOD:20261210T090000Z/PT1H
EXDATE;VALUE=DATE:20261215",
    );
    assert_eq!(days(&all), [1, 3, 8, 10]);
    let cadence = all[0].about.repeats.as_ref().unwrap();
    assert_eq!(cadence.often, "Every Tuesday");
    assert_eq!(cadence.ends.as_deref(), Some("3 times"));
}

#[test]
fn lays_out_dates_without_a_rule_and_whole_days() {
    let dates = read("DTSTART:20261201T100000Z\nRDATE:20261205T100000Z");
    assert_eq!(days(&dates), [1, 5]);
    assert_eq!(
        dates[0].about.repeats,
        Some(Cadence::endless("On set dates"))
    );
    let whole = read(
        "DTSTART;VALUE=DATE:20261201
RRULE:FREQ=DAILY;UNTIL=20261205
EXDATE;VALUE=DATE:20261203
RDATE;VALUE=DATE:20261220",
    );
    assert_eq!(days(&whole), [1, 2, 4, 5, 20]);
}

#[test]
fn a_series_cut_from_its_start_has_no_times() {
    let cut = read("DTSTART:20261203T100000Z\nRRULE:FREQ=DAILY;UNTIL=20261202T100000Z");
    assert!(days(&cut).is_empty());
}

#[test]
fn says_which_times_repeat_and_which_were_changed() {
    let all = all();
    let standups: Vec<&Occurrence> = all.iter().filter(|each| each.uid == "standup").collect();
    assert!(!standups[0].changed);
    assert!(standups[2].changed);
    let cadence = Cadence::endless("Every Monday, Tuesday, Wednesday and Thursday");
    assert_eq!(standups[0].about.repeats.as_ref(), Some(&cadence));
    assert_eq!(standups[2].about.repeats.as_ref(), Some(&cadence));
    let christmas = all.iter().find(|each| each.uid == "christmas").unwrap();
    assert_eq!(christmas.about.repeats, None);
}

#[test]
fn reads_escaped_text() {
    let all = read(
        r"SUMMARY:Lunch\, then\; walk\nhome
LOCATION:Café Nord\nMain St 1\, Town
DESCRIPTION:One\nTwo\, three\; four
DTSTART:20261201T100000Z",
    );
    assert_eq!(all[0].title, "Lunch, then; walk home");
    assert_eq!(
        all[0].location.as_deref(),
        Some("Café Nord, Main St 1, Town")
    );
    assert_eq!(all[0].description.as_deref(), Some("One\nTwo, three; four"));
}

#[test]
fn a_place_stands_in_for_a_missing_location() {
    let all = read(
        "LOCATION:https://meet.example.com/a
X-APPLE-STRUCTURED-LOCATION;VALUE=URI;X-TITLE=Hall:geo:59.3,18.0
DTSTART:20261201T100000Z",
    );
    assert_eq!(all[0].location.as_deref(), Some("Hall"));
    assert_eq!(all[0].about.links.meetings, ["https://meet.example.com/a"]);
}

#[test]
fn an_instant_goes_off_for_one_of_the_times() {
    let all = read(
        "DTSTART:20261201T100000Z
RRULE:FREQ=DAILY;COUNT=4
BEGIN:VALARM
TRIGGER;VALUE=DATE-TIME:20261202T080000Z
END:VALARM
BEGIN:VALARM
TRIGGER:-PT10M
END:VALARM",
    );
    let counts: Vec<usize> = all.iter().map(|each| each.alarms.len()).collect();
    assert_eq!(counts, [1, 2, 1, 1]);
}

#[test]
fn floating_times_go_by_the_feeds_zone() {
    let feed = |zone: &str| {
        format!(
            "BEGIN:VCALENDAR
{zone}BEGIN:VEVENT
UID:a
DTSTART:20261201T100000
DTEND:20261201T110000
RRULE:FREQ=DAILY;COUNT=2
END:VEVENT
END:VCALENDAR"
        )
    };
    let now = Utc.with_ymd_and_hms(2026, 11, 30, 13, 35, 0).unwrap();
    let first = |zone: &str| {
        let all = occurrences(&feed(zone), window(), now).unwrap();
        assert_eq!(all.len(), 2);
        all.iter().map(|each| each.when.starts()).min().unwrap()
    };
    let tokyo = Utc.with_ymd_and_hms(2026, 12, 1, 1, 0, 0).unwrap();
    assert_eq!(first("X-WR-TIMEZONE:Asia/Tokyo\n"), tokyo.timestamp());
    let wall = NaiveDate::from_ymd_opt(2026, 12, 1)
        .unwrap()
        .and_hms_opt(10, 0, 0)
        .unwrap();
    assert_eq!(first(""), Zone::Here.instant(wall));
}
