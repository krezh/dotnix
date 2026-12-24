use icalendar::EventLike as _;

use super::*;
use crate::features::clock::testing::event;

fn of(lines: &str) -> Links {
    let event = event(lines);
    let location = event.get_location().map(str::to_owned);
    let description = event.get_description().map(str::to_owned);
    Links::of(&event, location.as_deref(), description.as_deref())
}

#[test]
fn a_page_does_not_hide_the_meeting() {
    let links = of("URL:https://example.com/agenda
CONFERENCE;VALUE=URI:https://video.example.com/1
CONFERENCE;VALUE=URI:tel:+123456789
X-GOOGLE-CONFERENCE:https://meet.google.com/abc");
    assert!(
        links
            .meetings
            .contains(&"https://video.example.com/1".to_owned())
    );
    assert!(
        links
            .meetings
            .contains(&"https://meet.google.com/abc".to_owned())
    );
    assert_eq!(links.meetings.len(), 2);
    assert_eq!(links.others, ["https://example.com/agenda"]);
    assert_eq!(links.rest().count(), 1);
}

#[test]
fn a_url_is_a_meeting_by_its_host() {
    let links = of("URL:https://us02web.zoom.us/j/1\nLOCATION:https://us02web.zoom.us/j/1");
    assert_eq!(links.meetings, ["https://us02web.zoom.us/j/1"]);
    assert!(links.others.is_empty());
    assert!(!meeting("https://notzoom.us/j/1"));
    assert!(!meeting("https://example.com/meet.google.com"));
}

#[test]
fn a_location_that_is_an_address_is_a_meeting() {
    assert_eq!(
        of("LOCATION:https://video.example.com/1").meetings,
        ["https://video.example.com/1"]
    );
    let hall = of("LOCATION:Hall 2 (https://example.com/map)");
    assert!(hall.meetings.is_empty());
    assert_eq!(hall.others, ["https://example.com/map"]);
}

#[test]
fn a_description_lends_its_meeting_or_only_link() {
    let links = of("DESCRIPTION:Notes https://example.com/a then https://meet.google.com/b");
    assert_eq!(links.meetings, ["https://meet.google.com/b"]);
    assert!(links.others.is_empty());
    let links = of("DESCRIPTION:See https://example.com/a and https://example.com/b.");
    assert!(links.meetings.is_empty());
    assert_eq!(links.others, ["https://example.com/a"]);
}
