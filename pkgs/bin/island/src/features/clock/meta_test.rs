use super::*;

fn of(lines: &str) -> Meta {
    let feed: Feed = format!("BEGIN:VCALENDAR\n{lines}\nEND:VCALENDAR")
        .parse()
        .unwrap();
    Meta::of(&feed)
}

#[test]
fn reads_what_a_feed_says_of_itself() {
    let meta = of("X-WR-CALNAME:Work
X-WR-CALDESC:Meetings\\, mostly\\nand leave
X-APPLE-CALENDAR-COLOR:#FF9500FF
X-PUBLISHED-TTL:PT1H");
    assert_eq!(meta.name.as_deref(), Some("Work"));
    assert_eq!(meta.about.as_deref(), Some("Meetings, mostly, and leave"));
    assert_eq!(meta.color, Some("peach"));
    assert_eq!(meta.every, Some(Duration::from_secs(3_600)));
}

#[test]
fn the_standard_properties_come_first() {
    let meta = of("COLOR:green
X-APPLE-CALENDAR-COLOR:#FF9500
REFRESH-INTERVAL;VALUE=DURATION:P1D
X-PUBLISHED-TTL:PT1H");
    assert_eq!(meta.color, Some("green"));
    assert_eq!(meta.every, Some(Duration::from_secs(86_400)));
}

#[test]
fn nothing_said_or_senseless_is_left_out() {
    assert_eq!(of("VERSION:2.0"), Meta::default());
    assert_eq!(
        of("REFRESH-INTERVAL:-PT1H\nCOLOR:nonsense"),
        Meta::default()
    );
}

#[test]
fn long_descriptions_are_cut() {
    let about = of(&format!("X-WR-CALDESC:{}", "å".repeat(300)))
        .about
        .unwrap();
    assert_eq!(about.chars().count(), MOST_ABOUT + 1);
    assert!(about.ends_with('…'));
}
