use super::*;

fn cadence(rule: &str) -> Cadence {
    // A Thursday.
    of(rule, NaiveDate::from_ymd_opt(2026, 12, 24).unwrap())
}

fn words(rule: &str) -> String {
    cadence(rule).often
}

#[test]
fn days_and_weeks() {
    assert_eq!(words("FREQ=DAILY"), "Every day");
    assert_eq!(words("FREQ=DAILY;INTERVAL=3"), "Every 3 days");
    assert_eq!(words("FREQ=WEEKLY"), "Every Thursday");
    assert_eq!(words("FREQ=WEEKLY;INTERVAL=2"), "Every 2 weeks on Thursday");
    assert_eq!(
        words("FREQ=WEEKLY;BYDAY=TH,MO,TU"),
        "Every Monday, Tuesday and Thursday"
    );
    assert_eq!(words("FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR"), "Every weekday");
    assert_eq!(words("FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR"), "Every weekday");
}

#[test]
fn months_and_years() {
    assert_eq!(words("FREQ=MONTHLY"), "Every month on the 24th");
    assert_eq!(
        words("FREQ=MONTHLY;BYMONTHDAY=22"),
        "Every month on the 22nd"
    );
    assert_eq!(
        words("FREQ=MONTHLY;BYMONTHDAY=-1"),
        "Every month on the last day"
    );
    assert_eq!(
        words("FREQ=MONTHLY;BYDAY=-1FR"),
        "Every month on the last Friday"
    );
    assert_eq!(
        words("FREQ=MONTHLY;INTERVAL=2;BYDAY=TU;BYSETPOS=2"),
        "Every 2 months on the second Tuesday"
    );
    assert_eq!(
        words("FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1"),
        "Every month on the last weekday"
    );
    assert_eq!(words("FREQ=YEARLY"), "Every year on 24 December");
    assert_eq!(
        words("FREQ=YEARLY;BYMONTH=11;BYDAY=4TH"),
        "Every year on the fourth Thursday of November"
    );
}

#[test]
fn ends_and_what_words_cannot_say() {
    let ends = |rule: &str, end: &str| {
        let ends = Some(end.to_owned());
        let often = "Every day".to_owned();
        assert_eq!(cadence(rule), Cadence { often, ends });
    };
    ends("FREQ=DAILY;UNTIL=20270103T100000Z", "Until 3 Jan 2027");
    ends("FREQ=DAILY;COUNT=10", "10 times");
    ends("FREQ=DAILY;COUNT=1", "1 time");
    assert_eq!(cadence("FREQ=DAILY"), Cadence::endless("Every day"));
    assert_eq!(words("FREQ=MONTHLY;BYMONTHDAY=1,15"), "Every month");
    assert_eq!(words("FREQ=YEARLY;BYWEEKNO=20"), "Every year");
    assert_eq!(words("INTERVAL=2"), "Repeats");
}
