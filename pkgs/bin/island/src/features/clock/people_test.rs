use super::*;
use crate::features::clock::testing::event;

fn asked() -> Raw {
    event(
        r#"ORGANIZER;CN="Doe, Kim":mailto:kim@example.com
ATTENDEE;CN=Alex;ROLE=OPT-PARTICIPANT;PARTSTAT=DECLINED:MAILTO:Alex@Example.com
ATTENDEE;PARTSTAT=ACCEPTED:mailto:sam@example.com
ATTENDEE;CN=Room 3;EMAIL=room3@example.com:urn:uuid:1
ATTENDEE:invalid:nobody"#,
    )
}

#[test]
fn reads_who_is_there() {
    let event = asked();
    assert_eq!(
        organizer(&event),
        Some(Person {
            name: Some("Doe, Kim".to_owned()),
            email: Some("kim@example.com".to_owned()),
        })
    );
    let guests = guests(&event);
    assert_eq!(guests.len(), 3);
    assert_eq!(guests[0].role, Role::Optional);
    assert_eq!(guests[0].reply, Reply::Declined);
    assert_eq!(guests[1].person.name, None);
    assert_eq!(guests[1].role, Role::Required);
    assert_eq!(guests[2].person.email.as_deref(), Some("room3@example.com"));
    assert_eq!(guests[2].reply, Reply::Waiting);
}

#[test]
fn finds_the_owners_reply() {
    let guests = guests(&asked());
    let own = |address: &str| own_reply(&guests, &[address.to_owned()]);
    assert_eq!(own("alex@example.com"), Some(Reply::Declined));
    assert_eq!(own("kim@example.com"), None);
    assert_eq!(own_reply(&guests, &[]), None);
}
