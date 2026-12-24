//! Who arranges an event, who is asked to it, and what they answered.

use icalendar::{Component, Event as Raw, Property};

use super::values::parameter;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub name: Option<String>,
    pub email: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Chair,
    Required,
    Optional,
    /// Told of it, not expected.
    Informed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Accepted,
    Declined,
    Tentative,
    Delegated,
    /// None yet.
    Waiting,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guest {
    pub person: Person,
    pub role: Role,
    pub reply: Reply,
}

fn person(property: &Property) -> Option<Person> {
    let value = property.value().trim();
    let address = match value.split_at_checked(7) {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("mailto:") => Some(rest),
        _ => parameter(property, "EMAIL"),
    };
    let person = Person {
        name: parameter(property, "CN").map(str::to_owned),
        email: address
            .map(str::trim)
            .filter(|address| address.contains('@'))
            .map(str::to_owned),
    };
    (person.name.is_some() || person.email.is_some()).then_some(person)
}

fn guest(property: &Property) -> Option<Guest> {
    let upper = |name| parameter(property, name).map(str::to_ascii_uppercase);
    Some(Guest {
        person: person(property)?,
        role: match upper("ROLE").as_deref() {
            Some("CHAIR") => Role::Chair,
            Some("OPT-PARTICIPANT") => Role::Optional,
            Some("NON-PARTICIPANT") => Role::Informed,
            _ => Role::Required,
        },
        reply: match upper("PARTSTAT").as_deref() {
            Some("ACCEPTED") => Reply::Accepted,
            Some("DECLINED") => Reply::Declined,
            Some("TENTATIVE") => Reply::Tentative,
            Some("DELEGATED") => Reply::Delegated,
            _ => Reply::Waiting,
        },
    })
}

pub fn organizer(event: &Raw) -> Option<Person> {
    person(event.properties().get("ORGANIZER")?)
}

pub fn guests(event: &Raw) -> Vec<Guest> {
    event
        .multi_properties()
        .get("ATTENDEE")
        .into_iter()
        .flatten()
        .filter_map(guest)
        .collect()
}

/// What the owner of one of `addresses` answered, if they are asked.
pub fn own_reply(guests: &[Guest], addresses: &[String]) -> Option<Reply> {
    guests
        .iter()
        .find(|guest| {
            guest.person.email.as_deref().is_some_and(|email| {
                addresses
                    .iter()
                    .any(|own| own.trim().eq_ignore_ascii_case(email))
            })
        })
        .map(|guest| guest.reply)
}

#[cfg(test)]
#[path = "people_test.rs"]
mod tests;
