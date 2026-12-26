use super::Link;

#[test]
fn a_webcal_link_is_saved_as_https_and_displays_only_the_host() {
    let link = Link::typed("webcal://Example.org/path/calendar.ics").unwrap();
    assert_eq!(link.written(), "https://Example.org/path/calendar.ics");
    assert_eq!(link.place(), "example.org");
    assert!(link.local().is_none());
}
