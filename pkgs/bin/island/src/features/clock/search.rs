//! Finding events by what is typed: in their titles, places, people and notes, and by calendar. A
//! repeating event is found once among those to come and once among those past.

use std::collections::{HashMap, HashSet};

use super::{
    facts,
    people::Person,
    state::{Calendar, Event},
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// Every event that matches, each time of a repeating one, by key.
    pub events: HashSet<String>,
    /// The events listed, by key: those under way or to come, the soonest first.
    pub upcoming: Vec<String>,
    /// The latest first.
    pub past: Vec<String>,
}

impl Found {
    /// The events listed, in order.
    pub fn listed(&self) -> impl Iterator<Item = &String> {
        self.upcoming.iter().chain(&self.past)
    }

    pub fn count(&self) -> usize {
        self.upcoming.len() + self.past.len()
    }
}

/// What the times of a repeating event share of their keys.
fn series(key: &str) -> &str {
    key.rsplit_once('|').map_or(key, |(series, _)| series)
}

/// Everything about the event that is searched, in lower case.
fn text(event: &Event, calendar: &Calendar) -> String {
    let place = facts::place(event).map(|(name, _)| name);
    let about = &event.about;
    let people = about
        .organizer
        .iter()
        .chain(about.guests.iter().map(|guest| &guest.person))
        .flat_map(|Person { name, email }| [name.as_deref(), email.as_deref()]);
    let mut text = String::new();
    for part in [
        Some(event.title.as_str()),
        place.as_deref(),
        event.location.as_deref(),
        event.description.as_deref(),
        Some(calendar.name(event)),
    ]
    .into_iter()
    .chain(people)
    .chain(about.categories.iter().map(|name| Some(name.as_str())))
    .flatten()
    {
        text.push_str(part);
        text.push('\n');
    }
    text.to_lowercase()
}

/// The events holding every word of `query`; `None` while there is none.
pub fn find(calendar: &Calendar, query: &str, now: i64) -> Option<Found> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    let mut known: HashMap<&str, bool> = HashMap::new();
    let hits: Vec<&Event> = calendar
        .events
        .iter()
        .filter(|event| {
            let holds = || {
                let text = text(event, calendar);
                words.iter().all(|word| text.contains(word))
            };
            if event.changed {
                holds()
            } else {
                *known.entry(series(&event.key)).or_insert_with(holds)
            }
        })
        .collect();
    let mut seen = HashSet::new();
    let upcoming = hits
        .iter()
        .filter(|event| event.ends() > now && seen.insert(series(&event.key)))
        .map(|event| event.key.clone())
        .collect();
    seen.clear();
    let past = hits
        .iter()
        .rev()
        .filter(|event| event.ends() <= now && seen.insert(series(&event.key)))
        .map(|event| event.key.clone())
        .collect();
    Some(Found {
        events: hits.iter().map(|event| event.key.clone()).collect(),
        upcoming,
        past,
    })
}

#[cfg(test)]
#[path = "search_test.rs"]
mod tests;
