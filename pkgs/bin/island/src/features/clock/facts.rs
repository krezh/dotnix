//! What an opened event says of itself, a fact at a time, each with its glyph and color.

use chrono::{Datelike, NaiveDate};

use super::{
    extras::File,
    fetch::host,
    people::{Guest, Reply},
    state::Event,
    words,
};
use crate::{
    theme::{GREEN, LAVENDER, MAUVE, PEACH, SAPPHIRE, TEAL},
    units,
};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Fact {
    pub glyph: &'static str,
    pub color: u32,
    pub title: String,
    /// Fainter, under it.
    pub note: String,
    /// In place of words, each opening its link.
    pub files: Vec<File>,
}

/// Where it is held: its name, or the start of its address, then the rest.
pub fn place(event: &Event) -> Option<(String, String)> {
    let place = event.about.place.as_ref();
    if let Some(name) = place.and_then(|place| place.name.as_ref()) {
        let address = place
            .and_then(|place| place.address.as_deref())
            .or(event.location.as_deref())
            .unwrap_or_default();
        let rest = address
            .strip_prefix(name.as_str())
            .map_or(address, |rest| rest.trim_start_matches([',', ' ']));
        return Some((name.clone(), rest.to_owned()));
    }
    let location = event.location.as_deref()?;
    let (first, rest) = location.split_once(", ").unwrap_or((location, ""));
    Some((first.to_owned(), rest.to_owned()))
}

/// `Wednesday 23 December, 16:00 – 17:00`, or for whole days `Monday 21 – Friday 25 December`,
/// with the year once it is another than `today`'s.
pub fn when(event: &Event, today: NaiveDate) -> String {
    let (first, last) = event.days();
    let year = if last.year() == today.year() {
        String::new()
    } else {
        format!(" {}", last.year())
    };
    let days = if first == last {
        format!("{}{year}", words::long_day(first))
    } else if (first.year(), first.month()) == (last.year(), last.month()) {
        format!(
            "{} – {}{year}",
            first.format("%A %-d"),
            words::long_day(last)
        )
    } else {
        format!(
            "{} – {}{year}",
            words::long_day(first),
            words::long_day(last)
        )
    };
    if event.all_day() {
        days
    } else {
        format!("{days}, {}", words::hours(event))
    }
}

/// `6 guests`, and `4 going, 1 maybe, 1 no reply`.
fn replies(guests: &[Guest]) -> (String, String) {
    let counts = [
        (Reply::Accepted, "going"),
        (Reply::Tentative, "maybe"),
        (Reply::Declined, "declined"),
        (Reply::Delegated, "delegated"),
        (Reply::Waiting, "no reply"),
    ]
    .into_iter()
    .filter_map(|(reply, word)| {
        let count = guests.iter().filter(|guest| guest.reply == reply).count();
        (count > 0).then(|| format!("{count} {word}"))
    })
    .collect::<Vec<_>>()
    .join(", ");
    (units::plural(guests.len(), "guest", "guests"), counts)
}

fn answer(reply: Reply) -> &'static str {
    match reply {
        Reply::Accepted => "You accepted",
        Reply::Declined => "You declined",
        Reply::Tentative => "You answered maybe",
        Reply::Delegated => "You sent someone else",
        Reply::Waiting => "You have not answered",
    }
}

/// The links that neither a button nor the description opens, each by its server's name.
fn more_links(event: &Event) -> Vec<File> {
    let description = event.description.as_deref().unwrap_or_default();
    event
        .about
        .links
        .rest()
        .filter(|link| !description.contains(link.as_str()))
        .map(|link| File {
            name: host(link),
            link: link.clone(),
        })
        .collect()
}

/// Only what the event has, `color` its own.
pub fn of(event: &Event, color: u32, today: NaiveDate) -> Vec<Fact> {
    let about = &event.about;
    let mut facts = vec![Fact {
        glyph: if event.all_day() {
            "calendar-day"
        } else {
            "calendar-event"
        },
        color,
        title: when(event, today),
        note: event
            .zone
            .as_ref()
            .map(|zone| zone.words())
            .unwrap_or_default(),
        ..Fact::default()
    }];
    if let Some((title, note)) = place(event) {
        facts.push(Fact {
            glyph: "calendar-maps",
            color: PEACH,
            title,
            note,
            ..Fact::default()
        });
    }
    if let Some(repeats) = &about.repeats {
        let changed = event.changed.then_some(if repeats.ends.is_some() {
            "this one was changed"
        } else {
            "This one was changed"
        });
        facts.push(Fact {
            glyph: "calendar-repeats",
            color: TEAL,
            title: repeats.often.clone(),
            note: repeats
                .ends
                .clone()
                .into_iter()
                .chain(changed.map(str::to_owned))
                .collect::<Vec<_>>()
                .join(" · "),
            ..Fact::default()
        });
    }
    if let Some(person) = &about.organizer
        && let Some(name) = person.name.as_ref().or(person.email.as_ref())
    {
        facts.push(Fact {
            glyph: "calendar-organizer",
            color: MAUVE,
            title: name.clone(),
            note: "Organizer".to_owned(),
            ..Fact::default()
        });
    }
    if !about.guests.is_empty() {
        let (count, replies) = replies(&about.guests);
        let (title, note) = match event.reply {
            Some(reply) => (answer(reply).to_owned(), format!("{count} · {replies}")),
            None => (count, replies),
        };
        facts.push(Fact {
            glyph: "calendar-guests",
            color: GREEN,
            title,
            note,
            ..Fact::default()
        });
    }
    if !about.files.is_empty() {
        facts.push(Fact {
            glyph: "calendar-files",
            color: LAVENDER,
            files: about.files.clone(),
            ..Fact::default()
        });
    }
    let more: Vec<File> = more_links(event);
    if !more.is_empty() {
        facts.push(Fact {
            glyph: "calendar-link",
            color: SAPPHIRE,
            files: more,
            ..Fact::default()
        });
    }
    facts
}

#[cfg(test)]
#[path = "facts_test.rs"]
mod tests;
