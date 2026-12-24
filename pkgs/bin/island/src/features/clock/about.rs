//! What an event says beyond when it is and what it is called, the same for all its times.

use icalendar::Event as Raw;

use super::{
    cadence::Cadence,
    extras::{self, File},
    links::Links,
    people::{self, Guest, Person},
    place::{self, Place},
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    pub repeats: Option<Cadence>,
    pub place: Option<Place>,
    pub organizer: Option<Person>,
    pub guests: Vec<Guest>,
    pub categories: Vec<String>,
    pub files: Vec<File>,
    pub links: Links,
    /// A name in the palette, in place of its calendar's.
    pub color: Option<&'static str>,
}

impl About {
    pub fn of(event: &Raw, repeats: Option<Cadence>) -> Self {
        Self {
            repeats,
            place: place::of(event),
            organizer: people::organizer(event),
            guests: people::guests(event),
            categories: extras::categories(event),
            files: extras::files(event),
            links: Links::default(),
            color: extras::color(event),
        }
    }
}
