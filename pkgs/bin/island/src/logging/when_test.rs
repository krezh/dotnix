use chrono::TimeZone;

use super::*;

#[test]
fn a_length_of_time_counts_back_from_now() {
    let now = Local.with_ymd_and_hms(2026, 12, 24, 11, 30, 0).unwrap();
    for (text, minutes) in [("30m", 30), ("1h", 60), ("-2h", 120), ("1d ago", 1440)] {
        let since = since(text, now);
        assert_eq!(
            since.micros,
            Some((now - TimeDelta::minutes(minutes)).timestamp_micros()),
            "{text}"
        );
    }
}

#[test]
fn days_start_at_midnight_and_the_rest_is_the_journal_s_to_read() {
    let now = Local.with_ymd_and_hms(2026, 12, 24, 11, 30, 0).unwrap();
    let start = Local.with_ymd_and_hms(2026, 12, 23, 0, 0, 0).unwrap();
    assert_eq!(
        since("yesterday", now).text,
        format!("@{}", start.timestamp())
    );
    assert_eq!(
        since("09:00", now),
        Since {
            text: "09:00".to_owned(),
            micros: None
        }
    );
}
