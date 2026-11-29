use super::*;

#[test]
fn reads_webcal_as_https() {
    assert_eq!(
        address("webcal://calendar.proton.me/api/calendar/v1/url/abc/calendar.ics?CacheKey=x")
            .unwrap(),
        "https://calendar.proton.me/api/calendar/v1/url/abc/calendar.ics?CacheKey=x"
    );
    assert_eq!(
        address(" https://example.com/a.ics ").unwrap(),
        "https://example.com/a.ics"
    );
}

#[test]
fn refuses_what_is_not_a_link() {
    assert!(address("calendar.example").is_err());
    assert!(address("ftp://example.com/a.ics").is_err());
    assert!(address("http://example.com/a.ics").is_err());
    assert!(address("https:///a.ics").is_err());
    assert!(address("https://exa mple.com/a.ics").is_err());
}

#[test]
fn names_only_the_host() {
    assert_eq!(
        host("https://calendar.google.com/calendar/ical/secret/basic.ics"),
        "calendar.google.com"
    );
    assert_eq!(
        host("webcal://user:pass@Cal.Example.com/x"),
        "cal.example.com"
    );
}
