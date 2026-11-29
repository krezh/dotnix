use chrono::Weekday;

use super::*;

fn parse(text: &str) -> Result<Settings, String> {
    let value: toml::Value = toml::from_str(text).unwrap();
    parse_settings::<Settings>(&value).and_then(|settings| settings.check().map(|()| settings))
}

#[test]
fn unset_takes_defaults() {
    let settings = parse("").unwrap();
    assert!(settings.enabled());
    assert!(settings.allow_adding());
    assert_eq!(settings.sync_seconds(), DEFAULT_SYNC_SECONDS);
    assert_eq!(settings.week_start(), Weekday::Mon);
    assert!(!settings.reminder_fixed());
    assert!(settings.use_event_alarms());
}

#[test]
fn reads_everything() {
    let settings = parse(
        r#"
        sync_seconds = 300
        allow_adding = false
        week_start = "sunday"
        [[calendars]]
        name = "Work"
        color = "sapphire"
        url_file = "/run/secrets/calendar/work"
        show = true
        [reminders]
        minutes_before = 5
        [tooltip]
        next_event = false
        [dashboard]
        days = 2
        max_events = 4
        "#,
    )
    .unwrap();
    assert_eq!(settings.week_start(), Weekday::Sun);
    assert!(!settings.allow_adding());
    assert!(settings.reminder_fixed());
    assert!(!settings.next_event_tip());
    assert_eq!(settings.dashboard_days(), 2);
    assert_eq!(settings.calendars[0].show, Some(true));
}

#[test]
fn refuses_what_cannot_work() {
    assert!(parse("week_start = \"someday\"").is_err());
    assert!(parse("sync_seconds = 5").is_err());
    assert!(parse("[[calendars]]\nname = \"A\"\nurl_file = \"/a\"\ncolor = \"red\"").is_err());
    assert!(
        parse("[[calendars]]\nname = \"A\"\nurl_file = \"/a\"\n[[calendars]]\nname = \"a\"\nurl_file = \"/b\"")
            .is_err()
    );
    assert!(parse("[[calendars]]\nname = \"A\"\nurl = \"https://x\"").is_err());
}
