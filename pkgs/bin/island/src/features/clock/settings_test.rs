use chrono::NaiveTime;

use super::*;
use crate::features::parse_settings;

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
    assert!(!settings.reminders.fixed());
    assert_eq!(settings.before(), [DEFAULT_REMINDER_MINUTES]);
    let leads = settings.leads(&Reminders::default(), &Remind::Default, Some(&[10]));
    assert!(leads.all_day.is_empty());
    assert!(leads.use_alarms);
    assert_eq!(settings.maps(), Maps::OpenStreetMap);
}

#[test]
fn reads_everything() {
    let settings = parse(
        r#"
        sync_seconds = 300
        allow_adding = false
        week_start = "sunday"
        addresses = ["alex@example.com"]
        maps = "google"
        [[calendars]]
        name = "Work"
        color = "sapphire"
        url_file = "/run/secrets/calendar/work"
        show = true
        [reminders]
        before = ["1h", "10m", "1d", "60m"]
        all_day = [{ days_before = 1, at = "09:00" }, { at = "08:00" }]
        [tooltip]
        next_event = false
        [dashboard]
        days = 2
        max_events = 4
        "#,
    )
    .unwrap();
    assert_eq!(settings.week_start(), Weekday::Sun);
    assert_eq!(settings.addresses, ["alex@example.com"]);
    assert_eq!(settings.maps(), Maps::Google);
    assert!(parse("maps = \"bing\"").is_err());
    assert!(!settings.allow_adding());
    assert!(settings.reminders.fixed());
    assert_eq!(settings.before(), [10, 60, 1_440]);
    let at = |days_before, hour| AllDay {
        days_before,
        at: NaiveTime::from_hms_opt(hour, 0, 0).unwrap(),
    };
    let leads = settings.leads(&Reminders::default(), &Remind::Default, Some(&[10]));
    assert_eq!(leads.all_day, [at(1, 9), at(0, 8)]);
    assert!(!settings.next_event_tip());
    assert_eq!(settings.dashboard_days(), 2);
    assert_eq!(settings.calendars[0].show, Some(true));
}

#[test]
fn refuses_what_cannot_work() {
    assert!(parse("week_start = \"someday\"").is_err());
    assert!(parse("sync_seconds = 5").is_err());
    assert!(parse("addresses = [\"alex\"]").is_err());
    assert!(parse("[reminders]\nbefore = []").is_err());
    assert!(parse("[reminders]\nbefore = [\"soon\"]").is_err());
    assert!(parse("[reminders]\nbefore = [\"10\"]").is_err());
    assert!(parse("[reminders]\nall_day = [{ at = \"25:00\" }]").is_err());
    assert!(parse("[[calendars]]\nname = \"A\"\nurl_file = \"/a\"\ncolor = \"red\"").is_err());
    assert!(
        parse("[[calendars]]\nname = \"A\"\nurl_file = \"/a\"\n[[calendars]]\nname = \"a\"\nurl_file = \"/b\"")
            .is_err()
    );
    assert!(parse("[[calendars]]\nname = \"A\"\nurl = \"https://x\"").is_err());
}

#[test]
fn a_calendar_has_its_own_reminders() {
    let settings = parse(
        r#"
        [reminders]
        before = ["1d", "1h"]
        all_day = [{ at = "08:00" }]
        [[calendars]]
        name = "Plain"
        url_file = "/a"
        [[calendars]]
        name = "Muted"
        url_file = "/b"
        reminders.enable = false
        [[calendars]]
        name = "Own"
        url_file = "/c"
        reminders = { before = ["5m"], all_day = [], use_event_alarms = false }
        [[calendars]]
        name = "On"
        url_file = "/d"
        reminders.enable = true
        "#,
    )
    .unwrap();
    let leads = |index: usize, set: Option<&[u32]>| {
        settings.leads(&settings.calendars[index].reminders, &Remind::Default, set)
    };
    let set: Option<&[u32]> = Some(&[60, 1_440]);
    let plain = leads(0, set);
    assert_eq!(plain.before.as_deref(), set);
    assert_eq!(plain.all_day.len(), 1);
    assert!(plain.use_alarms);
    assert_eq!(leads(1, set).before, None);
    let own = leads(2, set);
    assert_eq!(own.before, Some(vec![5]));
    assert!(own.all_day.is_empty());
    assert!(!own.use_alarms);
    // With reminders off for the rest, only one turned on itself has any.
    assert_eq!(leads(0, None).before, None);
    assert_eq!(leads(2, None).before, None);
    assert_eq!(leads(3, None).before, Some(vec![60, 1_440]));
    let wrong = "[[calendars]]\nname = \"A\"\nurl_file = \"/a\"\nreminders.before = [\"soon\"]";
    let error = parse(wrong).unwrap_err();
    assert!(error.contains("got \"soon\""), "{error}");
    assert!(
        error.contains("calendars[0].reminders.before[0]"),
        "{error}"
    );
    let second = "[[calendars]]\nname = \"A\"\nurl_file = \"/a\"\n[[calendars]]\nname = \"B\"\nurl_file = \"/b\"\ncolor = \"beige\"";
    let error = parse(second).unwrap_err();
    assert!(error.contains("in `calendars[1].color`"), "{error}");
}

#[test]
fn what_is_picked_for_a_calendar_wins_unless_the_config_sets_it() {
    let settings = parse(
        r#"
        [[calendars]]
        name = "Own"
        url_file = "/a"
        reminders.before = ["5m"]
        "#,
    )
    .unwrap();
    let free = Reminders::default();
    let picked = Remind::Before(vec![15, 60]);
    let leads = |own: &Reminders, picked: &Remind, set: Option<&[u32]>| {
        settings.leads(own, picked, set).before
    };
    assert_eq!(leads(&free, &picked, Some(&[10])), Some(vec![15, 60]));
    assert_eq!(leads(&free, &picked, None), Some(vec![15, 60]));
    assert_eq!(leads(&free, &Remind::Off, Some(&[10])), None);
    let own = &settings.calendars[0].reminders;
    assert_eq!(leads(own, &picked, Some(&[10])), Some(vec![5]));
    assert_eq!(leads(own, &Remind::Off, Some(&[10])), Some(vec![5]));
}

#[test]
fn a_calendar_comes_from_a_link_or_a_path() {
    let of = |lines: &str| parse(&format!("[[calendars]]\nname = \"A\"\n{lines}"));
    let path = of("path = \"/home/alex/work\"").unwrap();
    assert_eq!(path.calendars[0].local(), Some("/home/alex/work".into()));
    assert!(of("").is_err());
    assert!(of("path = \"work\"").is_err());
    assert!(of("path = \"/a\"\nurl_file = \"/b\"").is_err());
    assert!(of("path = \"/a\"\ntoken_file = \"/b\"").is_err());
}

#[test]
fn a_login_is_a_password_or_a_token() {
    let of = |lines: &str| {
        parse(&format!(
            "[[calendars]]\nname = \"A\"\nurl_file = \"/a\"\n{lines}"
        ))
        .map(|settings| settings.calendars[0].login())
    };
    assert_eq!(of("").unwrap(), None);
    let basic = Login::Basic {
        username: "alex".to_owned(),
        password_file: "/p".into(),
    };
    let password = "username = \"alex\"\npassword_file = \"/p\"";
    assert_eq!(of(password).unwrap(), Some(basic));
    let token = Login::Bearer {
        token_file: "/t".into(),
    };
    assert_eq!(of("token_file = \"/t\"").unwrap(), Some(token));
    assert!(of("username = \"alex\"").is_err());
    assert!(of(&format!("{password}\ntoken_file = \"/t\"")).is_err());
}

#[test]
fn snoozes_are_times() {
    assert_eq!(parse("").unwrap().snoozes(), [DEFAULT_SNOOZE_MINUTES]);
    let some = parse("snooze = [\"10m\", \"1h\"]").unwrap();
    assert_eq!(some.snoozes(), [10, 60]);
    assert!(parse("snooze = []").unwrap().snoozes().is_empty());
    assert!(parse("snooze = [\"later\"]").is_err());
    assert!(parse("snooze = [\"0m\"]").is_err());
}
