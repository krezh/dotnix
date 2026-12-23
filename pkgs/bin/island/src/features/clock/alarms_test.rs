use chrono::{TimeZone, Utc};
use icalendar::Calendar;

use super::*;

fn read(alarms: &[&str]) -> Vec<Alarm> {
    let alarms: String = alarms
        .iter()
        .map(|lines| format!("BEGIN:VALARM\n{lines}\nEND:VALARM\n"))
        .collect();
    let feed: Calendar = format!(
        "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:test\nDTSTART:20261201T100000Z\n\
         DTEND:20261201T110000Z\n{alarms}END:VEVENT\nEND:VCALENDAR"
    )
    .parse()
    .unwrap();
    let zones = Zones::read(&feed, 0);
    let event = feed.calendar_events().next().unwrap();
    of(event.event(), &zones).to_vec()
}

fn triggers(alarms: &[&str]) -> Vec<Trigger> {
    read(alarms).iter().map(|alarm| alarm.trigger).collect()
}

#[test]
fn keeps_every_trigger() {
    assert_eq!(
        triggers(&[
            "ACTION:DISPLAY\nTRIGGER:-PT10M",
            "ACTION:AUDIO\nTRIGGER;RELATED=START:-P1D",
            "ACTION:DISPLAY\nTRIGGER:PT5M",
        ]),
        [
            Trigger::Start(-600),
            Trigger::Start(-86_400),
            Trigger::Start(300)
        ]
    );
}

#[test]
fn reads_triggers_from_the_end() {
    assert_eq!(
        triggers(&[
            "TRIGGER;RELATED=END:-PT5M",
            "TRIGGER;VALUE=DURATION;RELATED=end:PT0S",
        ]),
        [Trigger::End(-300), Trigger::End(0)]
    );
}

#[test]
fn reads_instants() {
    let at = Utc
        .with_ymd_and_hms(2026, 12, 1, 8, 0, 0)
        .unwrap()
        .timestamp();
    assert_eq!(
        triggers(&[
            "TRIGGER;VALUE=DATE-TIME:20261201T080000Z",
            "TRIGGER;VALUE=DATE-TIME;TZID=Europe/Stockholm:20261201T090000",
        ]),
        [Trigger::At(at), Trigger::At(at)]
    );
}

#[test]
fn leaves_out_unreadable_ones_and_knows_none() {
    assert_eq!(
        triggers(&[
            "ACTION:NONE\nTRIGGER;VALUE=DATE-TIME:19760401T005545Z",
            "ACTION:DISPLAY\nTRIGGER:soon",
            "ACTION:DISPLAY",
        ]),
        [Trigger::Never]
    );
}

#[test]
fn keeps_descriptions() {
    let alarms = read(&[
        "TRIGGER:-PT10M\nDESCRIPTION:Bring keys\\, badge",
        "TRIGGER:-PT5M\nDESCRIPTION:",
        "TRIGGER:-PT1M",
    ]);
    let descriptions: Vec<Option<&str>> = alarms
        .iter()
        .map(|alarm| alarm.description.as_deref())
        .collect();
    assert_eq!(descriptions, [Some("Bring keys, badge"), None, None]);
}
