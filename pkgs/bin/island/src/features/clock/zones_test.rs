use chrono::{NaiveDate, Utc};

use super::*;

fn wall_of(month: u32, day: u32, hour: u32, minute: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, month, day)
        .unwrap()
        .and_hms_opt(hour, minute, 0)
        .unwrap()
}

fn zones(blocks: &str) -> Zones {
    let feed: Feed = format!("BEGIN:VCALENDAR\n{blocks}\nEND:VCALENDAR")
        .parse()
        .unwrap();
    let to = Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap();
    Zones::read(&feed, to.timestamp())
}

/// Central European time as Exchange writes it, under a name of its own.
const CUSTOM: &str = "BEGIN:VTIMEZONE
TZID:Customized Time Zone
BEGIN:STANDARD
DTSTART:16010101T030000
TZOFFSETFROM:+0200
TZOFFSETTO:+0100
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=10
END:STANDARD
BEGIN:DAYLIGHT
DTSTART:16010101T020000
TZOFFSETFROM:+0100
TZOFFSETTO:+0200
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=3
END:DAYLIGHT
END:VTIMEZONE";

#[test]
fn every_windows_zone_is_known_and_in_order() {
    assert!(windows_zones::ZONES.is_sorted_by(|a, b| a.0 < b.0));
    for (windows, iana) in windows_zones::ZONES {
        assert!(iana.parse::<Tz>().is_ok(), "{iana}");
        assert!(named(windows).is_some(), "{windows}");
    }
}

#[test]
fn reads_names_behind_a_prefix_and_in_quotes() {
    let stockholm = Some(chrono_tz::Europe::Stockholm);
    assert_eq!(
        named("W. Europe Standard Time"),
        Some(chrono_tz::Europe::Berlin)
    );
    assert_eq!(named("/mozilla.org/20050126_1/Europe/Stockholm"), stockholm);
    assert_eq!(named("\"Europe/Stockholm\""), stockholm);
    assert_eq!(named("Customized Time Zone"), None);
}

#[test]
fn a_described_zone_matches_the_one_it_copies() {
    let zone = zones(CUSTOM).get("Customized Time Zone");
    assert!(matches!(zone, Zone::Described(_)));
    let same = Zone::Named(chrono_tz::Europe::Stockholm);
    for wall in [
        wall_of(1, 15, 9, 0),
        wall_of(3, 29, 1, 59),
        wall_of(3, 29, 2, 30),
        wall_of(3, 29, 3, 0),
        wall_of(7, 1, 9, 0),
        wall_of(10, 25, 1, 59),
        wall_of(10, 25, 2, 30),
        wall_of(10, 25, 3, 0),
        wall_of(12, 1, 9, 0),
    ] {
        let instant = zone.instant(wall);
        assert_eq!(instant, same.instant(wall), "{wall}");
        assert_eq!(zone.wall(instant), same.wall(instant), "{wall}");
    }
}

#[test]
fn a_described_zone_can_name_its_place_or_stop_changing() {
    let zones = zones(
        "BEGIN:VTIMEZONE
TZID:Office
X-LIC-LOCATION:Asia/Tokyo
END:VTIMEZONE
BEGIN:VTIMEZONE
TZID:Stopped
BEGIN:DAYLIGHT
DTSTART:20200329T020000
TZOFFSETFROM:+0100
TZOFFSETTO:+0200
RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=3;UNTIL=20220327T010000Z
END:DAYLIGHT
BEGIN:STANDARD
DTSTART:20201025T030000
TZOFFSETFROM:+0200
TZOFFSETTO:+0100
RDATE:20211031T030000,20221030T030000
END:STANDARD
END:VTIMEZONE",
    );
    assert_eq!(zones.get("Office"), Zone::Named(chrono_tz::Asia::Tokyo));
    let july = wall_of(7, 1, 9, 0);
    assert_eq!(
        july.and_utc().timestamp() - zones.get("Stopped").instant(july),
        3_600
    );
    assert_eq!(zones.get("Nowhere"), Zone::Here);
}

#[test]
fn reads_offsets() {
    assert_eq!(utc_offset("+0530"), Some(19_800));
    assert_eq!(utc_offset("-083015"), Some(-30_615));
    assert_eq!(utc_offset("0100"), None);
    assert_eq!(utc_offset("+1"), None);
}

#[test]
fn moves_the_end_of_a_rule() {
    let to_wall = |at| wall_at(at + 3_600);
    assert_eq!(
        rule_on_wall("FREQ=DAILY;UNTIL=20261203T090000Z", to_wall),
        "FREQ=DAILY;UNTIL=20261203T100000Z"
    );
    assert_eq!(
        rule_on_wall("UNTIL=20261203;FREQ=DAILY", to_wall),
        "UNTIL=20261203T235959Z;FREQ=DAILY"
    );
}
