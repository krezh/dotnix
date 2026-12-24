use chrono::NaiveDate;

use super::*;

fn at(day: u32, hour: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, day)
        .unwrap()
        .and_hms_opt(hour, 0, 0)
        .unwrap()
}

fn abroad(name: &str, city: bool, from: NaiveDateTime, to: NaiveDateTime) -> Abroad {
    Abroad {
        name: name.to_owned(),
        city,
        from,
        to,
        other_day: false,
    }
}

#[test]
fn names_the_city_of_a_zone() {
    assert_eq!(city("Europe/London").as_deref(), Some("London"));
    assert_eq!(
        city("America/Argentina/Buenos_Aires").as_deref(),
        Some("Buenos Aires")
    );
    assert_eq!(city("Etc/GMT+3"), None);
    assert_eq!(city("UTC"), None);
}

#[test]
fn says_the_hours_there() {
    let mut there = abroad("London", true, at(23, 15), at(23, 16));
    assert_eq!(there.words(), "15:00 – 16:00 in London");
    there.other_day = true;
    assert_eq!(there.words(), "Wed 15:00 – Wed 16:00 in London");
    assert_eq!(
        abroad("UTC", false, at(23, 23), at(24, 1)).words(),
        "Wed 23:00 – Thu 01:00 · UTC"
    );
}
