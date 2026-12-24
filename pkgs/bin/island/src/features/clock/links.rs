//! What an event links to: where it is held online, and anything else.

use std::ops::Range;

use icalendar::{Component, Event as Raw, parser};

use super::fetch::host;

/// Where meetings are held, their subdomains included.
const MEETING_HOSTS: [&str; 10] = [
    "zoom.us",
    "zoomgov.com",
    "teams.microsoft.com",
    "teams.live.com",
    "teams.cloud.microsoft",
    "webex.com",
    "whereby.com",
    "gotomeeting.com",
    "chime.aws",
    "8x8.vc",
];

const CONFERENCE: &str = "CONFERENCE";
/// Properties of some calendars' own that only ever hold a meeting's address.
const MEETING_PROPERTIES: [&str; 2] = ["X-GOOGLE-CONFERENCE", "X-MICROSOFT-SKYPETEAMSMEETINGURL"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Links {
    /// Where it is held online, the likeliest first.
    pub meetings: Vec<String>,
    pub others: Vec<String>,
}

/// The addresses in `text`, where each stands.
pub fn find(text: &str) -> Vec<(Range<usize>, String)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = ["https://", "http://"]
        .iter()
        .filter_map(|scheme| text[from..].find(scheme))
        .min()
        .map(|at| from + at)
    {
        let rest = &text[start..];
        let end = rest
            .find(|char: char| char.is_whitespace() || matches!(char, '<' | '>' | '"' | ')' | ']'))
            .unwrap_or(rest.len());
        let link = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
        found.push((start..start + link.len(), link.to_owned()));
        from = start + end;
    }
    found
}

/// Whether `text` is an address and nothing else.
pub fn whole(text: &str) -> bool {
    matches!(&find(text)[..], [(range, _)] if *range == (0..text.len()))
}

fn meeting(link: &str) -> bool {
    let host = host(link);
    host.starts_with("meet.")
        || MEETING_HOSTS.iter().any(|known| {
            host.strip_suffix(known)
                .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        })
}

/// Gives every `CONFERENCE` of an event but the first a name of its own, `CONFERENCE-2` and so on,
/// as the crate keeps only the last of several.
pub fn number_meetings(component: &mut parser::Component<'_>) {
    let conferences = component
        .properties
        .iter_mut()
        .filter(|property| property.name == CONFERENCE);
    for (index, property) in conferences.enumerate().skip(1) {
        property.name = format!("{CONFERENCE}-{}", index + 1).into();
    }
}

impl Links {
    fn add(&mut self, link: String, meeting: bool) {
        if self.meetings.contains(&link) {
            return;
        }
        if meeting {
            self.others.retain(|other| *other != link);
            self.meetings.push(link);
        } else if !self.others.contains(&link) {
            self.others.push(link);
        }
    }

    /// Of those in the description, which opens its own, only meetings; and its first link, for an
    /// event with no other.
    pub fn of(event: &Raw, location: Option<&str>, description: Option<&str>) -> Self {
        let mut links = Self::default();
        let numbered = event
            .properties()
            .iter()
            .filter(|(name, _)| name.starts_with(CONFERENCE))
            .map(|(_, property)| property);
        let own = MEETING_PROPERTIES
            .iter()
            .filter_map(|name| event.properties().get(*name));
        for property in numbered.chain(own) {
            let link = property.value().trim();
            if whole(link) {
                links.add(link.to_owned(), true);
            }
        }
        if let Some(link) = event.get_url().map(str::trim).filter(|link| whole(link)) {
            links.add(link.to_owned(), meeting(link));
        }
        if let Some(location) = location {
            let online = whole(location);
            for (_, link) in find(location) {
                let meeting = online || meeting(&link);
                links.add(link, meeting);
            }
        }
        let described = description.map(find).unwrap_or_default();
        for (_, link) in described.iter().filter(|(_, link)| meeting(link)) {
            links.add(link.clone(), true);
        }
        if links == Self::default()
            && let Some((_, link)) = described.into_iter().next()
        {
            links.add(link, false);
        }
        links
    }

    pub fn meeting(&self) -> Option<&String> {
        self.meetings.first()
    }

    pub fn other(&self) -> Option<&String> {
        self.others.first()
    }

    /// Those past the first of each kind.
    pub fn rest(&self) -> impl Iterator<Item = &String> {
        self.meetings
            .iter()
            .skip(1)
            .chain(self.others.iter().skip(1))
    }
}

#[cfg(test)]
#[path = "links_test.rs"]
mod tests;
