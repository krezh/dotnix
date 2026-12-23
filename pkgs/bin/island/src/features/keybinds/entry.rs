//! A row of the browser: one keybind, or a family of them folded into one, such as Super with each
//! digit switching to its workspace; named, grouped and made searchable.

use std::collections::HashMap;

use super::{
    group::Group,
    keys::{self, Cap, Kind},
};
use crate::{
    apps,
    units::capitalise,
    wm::{Held, Keybind},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Entry {
    pub(super) group: Group,
    pub(super) name: String,
    pub(super) keys: Vec<Cap>,
    /// What it runs, as shown under its name.
    pub(super) action: String,
    pub(super) locked: bool,
    pub(super) repeats: bool,
    /// Handed to the compositor to do what it does; a family's first.
    pub(super) run: String,
    /// Each keybind of a family, with what it runs; empty for one keybind.
    pub(super) members: Vec<(Vec<Cap>, String)>,
    /// Lower case, for the search to look in.
    haystack: String,
}

impl Entry {
    /// Every word of `query` is in its name, keys or action.
    pub(super) fn matches(&self, words: &[String]) -> bool {
        words
            .iter()
            .all(|word| self.haystack.contains(word.as_str()))
    }
}

/// The words a search looks for, in lower case.
pub(super) fn query_words(query: &str) -> Vec<String> {
    query
        .to_lowercase()
        .split(|char: char| char.is_whitespace() || char == '+')
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The entries for every keybind, families folded, in the order of their groups then by name.
pub(super) fn entries(binds: Vec<Keybind>) -> Vec<Entry> {
    let mut families: HashMap<(Vec<Held>, Option<String>, Group, Kind), Vec<Keybind>> =
        HashMap::new();
    let mut single = Vec::new();
    for bind in binds {
        let group = group(&bind);
        match keys::kind(&bind.key) {
            Some(kind) => families
                .entry((
                    bind.held.clone(),
                    bind.submap.clone(),
                    group,
                    family_of(kind),
                ))
                .or_default()
                .push(bind),
            None => single.push(bind),
        }
    }
    let mut entries: Vec<Entry> = single.into_iter().map(one).collect();
    for ((_, _, group, kind), mut members) in families {
        let most = match kind {
            Kind::Digit(_) => 3,
            _ => 2,
        };
        if members.len() < most {
            entries.extend(members.into_iter().map(one));
            continue;
        }
        members.sort_by_key(|bind| keys::kind(&bind.key).map(Kind::place));
        entries.push(family(group, members));
    }
    entries
        .sort_by(|a, b| (&a.group, a.name.to_lowercase()).cmp(&(&b.group, b.name.to_lowercase())));
    entries
}

/// The family a key's kind stands for, whichever key of it this is.
fn family_of(kind: Kind) -> Kind {
    match kind {
        Kind::Digit(_) => Kind::Digit(0),
        Kind::Arrow(_) => Kind::Arrow(0),
        Kind::Wheel(_) => Kind::Wheel(0),
    }
}

fn caps(bind: &Keybind) -> Vec<Cap> {
    let mut caps: Vec<Cap> = bind.held.iter().copied().map(keys::held).collect();
    caps.push(keys::cap(&bind.key));
    caps
}

fn one(bind: Keybind) -> Entry {
    let keys = caps(&bind);
    let name = name(&bind);
    let action = shown(&bind);
    let haystack = format!(
        "{} {} {}",
        name.to_lowercase(),
        action.to_lowercase(),
        keys::words(&keys, std::slice::from_ref(&bind.key))
    );
    Entry {
        group: group(&bind),
        name,
        keys,
        action,
        locked: bind.locked,
        repeats: bind.repeats,
        run: bind.run,
        members: Vec::new(),
        haystack,
    }
}

fn family(group: Group, members: Vec<Keybind>) -> Entry {
    let first = &members[0];
    let kinds: Vec<Kind> = members
        .iter()
        .filter_map(|bind| keys::kind(&bind.key))
        .collect();
    let mut keys: Vec<Cap> = first.held.iter().copied().map(keys::held).collect();
    keys.extend(keys::family_caps(&kinds));
    let name = match kinds.first() {
        Some(Kind::Digit(_)) => without_number(&name(first)),
        _ => without_direction(&name(first)),
    };
    let actions: Vec<String> = members.iter().map(shown).collect();
    let action = match kinds.first() {
        Some(Kind::Digit(_)) => numbered(&actions),
        _ => joined(&actions),
    };
    let raw: Vec<String> = members.iter().map(|bind| bind.key.clone()).collect();
    let mut haystack = format!(
        "{} {} {}",
        name.to_lowercase(),
        action.to_lowercase(),
        keys::words(&keys, &raw)
    );
    for action in &actions {
        haystack.push(' ');
        haystack.push_str(&action.to_lowercase());
    }
    Entry {
        group,
        name,
        keys,
        action,
        locked: first.locked,
        repeats: first.repeats,
        run: first.run.clone(),
        members: members.iter().map(caps).zip(actions).collect(),
        haystack,
    }
}

fn group(bind: &Keybind) -> Group {
    if let Some(submap) = &bind.submap {
        return Group::Submap(submap.clone());
    }
    if let Some(command) = &bind.command {
        let words: Vec<&str> = command.split_whitespace().collect();
        let program = words.first().map_or("", |word| program(word));
        return match (program, words.get(1).copied(), words.get(2).copied()) {
            ("island", Some("ctl"), Some("brightness")) => Group::Media,
            ("island", Some("ctl"), _) => Group::Island,
            ("wpctl" | "playerctl" | "pamixer" | "pactl" | "brightnessctl", ..) => Group::Media,
            _ if bind.key.starts_with("XF86") => Group::Media,
            _ => Group::Apps,
        };
    }
    if bind.key.starts_with("XF86") {
        return Group::Media;
    }
    let hinted = bind.group.as_deref().and_then(Group::of_hint);
    let about_workspaces = bind
        .name
        .as_deref()
        .is_some_and(|name| name.to_lowercase().contains("workspace"));
    match hinted {
        Some(Group::Move | Group::Focus | Group::Windows) | None if about_workspaces => {
            Group::Workspaces
        }
        Some(group) => group,
        None => Group::Windows,
    }
}

/// The program's own name out of a path into the store.
fn program(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

fn name(bind: &Keybind) -> String {
    if let Some(name) = &bind.name {
        return name.clone();
    }
    if let Some(command) = &bind.command {
        let named = command_name(command);
        return if bind.action.starts_with("spawn-floating") {
            format!("{named}, floating")
        } else {
            named
        };
    }
    if let Some(about) = &bind.about {
        let name = tidy(about);
        let delta = bind.action.split_whitespace().nth(1);
        return match (name.strip_prefix("Change "), delta) {
            (Some(rest), Some(delta)) if delta.starts_with('-') => format!("Shrink {rest}"),
            (Some(rest), Some(delta)) if delta.starts_with(['+', '0', '.']) => {
                format!("Grow {rest}")
            }
            _ => name,
        };
    }
    let verb = bind.action.split_whitespace().next().unwrap_or_default();
    capitalise(&verb.replace('-', " "))
}

/// umbriel's account of an action as a name: its first clause, without the words every action
/// has.
fn tidy(about: &str) -> String {
    let clause = about.split(", ").next().unwrap_or(about);
    let clause = clause
        .replace(" or given", "")
        .replace(" by a fraction", "")
        .replace("'s client", "");
    let words: Vec<&str> = clause
        .split_whitespace()
        .filter(|word| !matches!(*word, "the" | "focused" | "selected"))
        .collect();
    capitalise(&words.join(" "))
}

fn command_name(command: &str) -> String {
    let words: Vec<&str> = command.split_whitespace().collect();
    let Some(first) = words.first() else {
        return String::new();
    };
    let program = program(first);
    let rest = &words[1..];
    match (program, rest) {
        ("island", ["ctl", rest @ ..]) => island_name(rest),
        ("wpctl", ["set-mute", ..]) => "Mute".to_owned(),
        ("wpctl", ["set-volume", ..]) if command.ends_with('+') => "Volume up".to_owned(),
        ("wpctl", ["set-volume", ..]) if command.ends_with('-') => "Volume down".to_owned(),
        ("playerctl", ["play-pause", ..]) => "Play or pause".to_owned(),
        ("playerctl", ["next", ..]) => "Next track".to_owned(),
        ("playerctl", ["previous", ..]) => "Previous track".to_owned(),
        _ => apps::app(program)
            .name
            .unwrap_or_else(|| capitalise(program)),
    }
}

fn island_name(words: &[&str]) -> String {
    match words {
        ["toggle" | "open", "switcher", "next"] => "Next window".to_owned(),
        ["toggle" | "open", "switcher", "prev" | "previous"] => "Previous window".to_owned(),
        ["toggle" | "open", "switcher", "same"] => "Same app\u{2019}s windows".to_owned(),
        ["toggle" | "open", "ai", "chat"] => "AI chat".to_owned(),
        ["toggle" | "open", "molt", ..] => "Software updates".to_owned(),
        ["toggle" | "open", "session"] => "Session menu".to_owned(),
        ["toggle" | "open", "which-key", menu] => format!("Which-key: {menu}"),
        ["toggle" | "open", rest @ ..] => capitalise(&rest.join(" ")),
        ["clear"] => "Clear notifications".to_owned(),
        ["brightness", .., "up"] => "Brighter".to_owned(),
        ["brightness", .., "down"] => "Dimmer".to_owned(),
        _ => capitalise(&words.join(" ")),
    }
}

/// What a keybind runs, with paths into the store cut to the program's name.
fn shown(bind: &Keybind) -> String {
    let words: Vec<&str> = bind
        .action
        .split_whitespace()
        .map(|word| {
            if word.starts_with("/nix/store/") {
                program(word)
            } else {
                word
            }
        })
        .collect();
    let words = match words.first() {
        Some(&"spawn") => &words[1..],
        _ => &words[..],
    };
    words.join(" ")
}

fn without_number(name: &str) -> String {
    name.trim_end_matches(|char: char| char.is_ascii_digit())
        .trim_end()
        .to_owned()
}

fn without_direction(name: &str) -> String {
    let words: Vec<&str> = name
        .split_whitespace()
        .filter(|word| {
            !matches!(
                word.to_lowercase().as_str(),
                "left" | "right" | "up" | "down" | "above" | "below"
            )
        })
        .collect();
    let mut words = words;
    while matches!(words.last(), Some(&"to" | &"the")) {
        words.pop();
    }
    words.join(" ")
}

/// `workspace-switch 1 --create` to `workspace-switch 10 --create` as
/// `workspace-switch 1…10 --create`.
fn numbered(actions: &[String]) -> String {
    let (Some(first), Some(last)) = (actions.first(), actions.last()) else {
        return String::new();
    };
    let first_words: Vec<&str> = first.split_whitespace().collect();
    let last_words: Vec<&str> = last.split_whitespace().collect();
    if first_words.len() != last_words.len() {
        return format!("{first} …");
    }
    first_words
        .iter()
        .zip(&last_words)
        .map(|(a, b)| {
            if a == b {
                (*a).to_owned()
            } else {
                format!("{a}…{b}")
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `window-focus-left` and the rest as `window-focus-left · right · up · down`.
fn joined(actions: &[String]) -> String {
    let Some(first) = actions.first() else {
        return String::new();
    };
    let stem = first.rsplit_once('-').map_or("", |(stem, _)| stem);
    if !stem.is_empty()
        && actions
            .iter()
            .all(|action| action.starts_with(&format!("{stem}-")))
    {
        let ends: Vec<&str> = actions
            .iter()
            .map(|action| &action[stem.len() + 1..])
            .collect();
        return format!("{stem}-{}", ends.join(" · "));
    }
    actions.join(" · ")
}

#[cfg(test)]
#[path = "entry_test.rs"]
mod tests;
