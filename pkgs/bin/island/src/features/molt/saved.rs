//! Molt's History: the builds island saved, newest first under the day each was built, narrowed
//! to a target and to a package they changed, the picked one's closure and services beside them,
//! and one opened read-only in the review. Failed builds are listed among them by when they failed.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use chrono::{Local, NaiveDate, TimeZone};
use molt_core::{
    build::{Target, present::failed_title},
    home::repository::Revision,
    report::{
        ChangeStatus, Report,
        flow::{self as review, Review},
        present::Ink,
        service_impact,
    },
    units::Hue,
};

use super::{
    failed::{self, FailedSide},
    history::{Entry, Failed, Fate, KEEP, Saved, Unread},
};
use crate::units::{self, plural};

/// Each target's tab, after All.
const TARGETS: [Target; 2] = [Target::NixOs, Target::HomeManager];

/// The counts a build's changes are told in, in this order.
const COUNTED: [(ChangeStatus, &str, Hue); 4] = [
    (ChangeStatus::Upgraded, "upgraded", Hue::Blue),
    (ChangeStatus::Added, "added", Hue::Green),
    (ChangeStatus::Removed, "removed", Hue::Red),
    (ChangeStatus::Downgraded, "downgraded", Hue::Yellow),
];

#[derive(Clone)]
pub enum Shelf {
    Reading,
    Unread(Unread),
    Read(Arc<[Entry]>),
}

/// A fact's name and value, and whether the value is mono, such as a store path or a commit.
pub type Fact = (&'static str, String, bool);

#[derive(Clone)]
pub enum Opened {
    Built(Box<OpenedBuild>),
    Failed(Failed),
}

/// What tells a build from the others across reads.
#[derive(Clone, PartialEq, Eq)]
pub enum Key {
    Built(Target, PathBuf),
    /// By its row.
    Failed(i64),
}

impl Key {
    fn of(entry: &Entry) -> Self {
        match entry {
            Entry::Built(saved) => Self::Built(saved.report.target, saved.report.output.clone()),
            Entry::Failed(failed) => Self::Failed(failed.id),
        }
    }

    fn is(&self, entry: &Entry) -> bool {
        match (self, entry) {
            (Self::Built(target, output), Entry::Built(saved)) => {
                saved.report.target == *target && saved.report.output == *output
            }
            (Self::Failed(id), Entry::Failed(failed)) => failed.id == *id,
            _ => false,
        }
    }
}

/// A saved build open in the review.
#[derive(Clone)]
pub struct OpenedBuild {
    pub review: Review,
    pub built_at: i64,
    pub fate: Option<Fate>,
    pub in_store: bool,
    pub generation: Option<u64>,
}

#[derive(Clone)]
pub struct History {
    pub shelf: Shelf,
    /// The host the builds are listed for.
    pub host: String,
    /// `None` for all.
    pub tab: Option<Target>,
    pub query: String,
    /// The first listed when none is, or it is not listed.
    pub picked: Option<Key>,
    pub opened: Option<Opened>,
    version: u64,
}

impl PartialEq for History {
    fn eq(&self, other: &Self) -> bool {
        self.version == other.version
    }
}

impl std::fmt::Debug for History {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("History")
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

pub enum Msg {
    Read(Result<Vec<Entry>, Unread>),
    /// Asked to read again, such as after the keyring is unlocked.
    Reading,
    Tab(Option<Target>),
    Query(String),
    /// A build by its place among all saved.
    Pick(usize),
    /// Opens the picked build in the review.
    Open,
    /// To the opened build's review; it never activates.
    Review(review::Msg),
}

impl History {
    pub fn open(host: String) -> Self {
        Self {
            shelf: Shelf::Reading,
            host,
            tab: None,
            query: String::new(),
            picked: None,
            opened: None,
            version: 0,
        }
    }

    /// The opened build's review; a failed one has none.
    pub fn review(&self) -> Option<&Review> {
        match &self.opened {
            Some(Opened::Built(opened)) => Some(&opened.review),
            _ => None,
        }
    }

    pub fn builds(&self) -> &[Entry] {
        match &self.shelf {
            Shelf::Read(builds) => builds,
            _ => &[],
        }
    }

    /// The builds the tab and filter keep, by their place among all saved.
    pub fn listed(&self) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        self.builds()
            .iter()
            .enumerate()
            .filter(|(_, entry)| self.tab.is_none_or(|tab| entry.target() == tab))
            .filter(|(_, entry)| match entry {
                Entry::Built(saved) => names(&saved.report, &query),
                Entry::Failed(failed) => failed::names(&failed.failure, &query),
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// Where the picked build is among all saved.
    pub fn picked(&self) -> Option<usize> {
        let listed = self.listed();
        let builds = self.builds();
        self.picked
            .as_ref()
            .and_then(|key| listed.iter().copied().find(|index| key.is(&builds[*index])))
            .or_else(|| listed.first().copied())
    }

    pub fn update(&mut self, msg: Msg) {
        self.version += 1;
        match msg {
            Msg::Read(Ok(builds)) => self.shelf = Shelf::Read(builds.into()),
            Msg::Read(Err(unread)) => self.shelf = Shelf::Unread(unread),
            Msg::Reading => self.shelf = Shelf::Reading,
            Msg::Tab(tab) => self.tab = tab,
            Msg::Query(query) => self.query = query,
            Msg::Pick(index) => {
                self.opened = None;
                self.picked = self.builds().get(index).map(Key::of);
            }
            Msg::Open => {
                self.opened = self.picked().map(|index| match &self.builds()[index] {
                    Entry::Built(saved) => Opened::Built(Box::new(OpenedBuild {
                        review: Review::open(saved.report.clone(), Vec::new()),
                        built_at: saved.built_at,
                        fate: saved.fate,
                        in_store: saved.in_store,
                        generation: saved.generation,
                    })),
                    Entry::Failed(failed) => Opened::Failed(failed.clone()),
                });
            }
            Msg::Review(review::Msg::Activate(_)) => {}
            Msg::Review(msg) => {
                if let Some(Opened::Built(opened)) = &mut self.opened {
                    opened.review.update(msg);
                }
            }
        }
    }
}

/// Whether one of its changes names the package typed, in any case; anything does for nothing
/// typed.
fn names(report: &Report, query: &str) -> bool {
    query.is_empty()
        || report
            .changes
            .iter()
            .any(|change| change.name.to_lowercase().contains(query))
}

/// The day heading a build goes under.
pub fn day(built: NaiveDate, today: NaiveDate) -> &'static str {
    match (today - built).num_days() {
        ..=0 => "Today",
        1..7 => "This week",
        _ => "Earlier",
    }
}

fn local(unix: i64) -> Option<chrono::DateTime<Local>> {
    Local.timestamp_opt(unix, 0).single()
}

/// `Thu 18 Dec, 10:08`.
pub fn when(unix: i64) -> String {
    local(unix)
        .map(|at| at.format("%a %-d %b, %H:%M").to_string())
        .unwrap_or_default()
}

fn signed(bytes: i64) -> (String, Ink) {
    let size = units::bytes(bytes.unsigned_abs());
    match bytes.signum() {
        1 => (format!("+{size}"), Ink::Grew),
        -1 => (format!("−{size}"), Ink::Shrank),
        _ => (size, Ink::Muted),
    }
}

/// The closure's change in size, `—` when it was not measured.
pub fn delta(report: &Report) -> (String, Ink) {
    report
        .sizes
        .map_or(("—".to_owned(), Ink::Muted), |(old, new)| {
            signed(new - old)
        })
}

/// `17.8 GB → 18.0 GB`, or the one size when it did not change.
fn range(report: &Report) -> Option<String> {
    let (old, new) = report.sizes?;
    let size = |bytes: i64| units::bytes(bytes.unsigned_abs());
    Some(if old == new {
        size(new)
    } else {
        format!("{} → {}", size(old), size(new))
    })
}

/// `23 upgraded · 4 added`, each count in its color, or that nothing changed.
pub fn counts(report: &Report) -> Vec<(String, Hue)> {
    let parts: Vec<_> = COUNTED
        .iter()
        .filter_map(|(status, word, hue)| {
            let count = report
                .changes
                .iter()
                .filter(|change| change.status == *status)
                .count();
            (count > 0).then(|| (format!("{count} {word}"), *hue))
        })
        .collect();
    if parts.is_empty() {
        return vec![("No changes".to_owned(), Hue::Overlay)];
    }
    let mut joined = Vec::with_capacity(parts.len() * 2);
    for (at, part) in parts.into_iter().enumerate() {
        if at > 0 {
            joined.push((" · ".to_owned(), Hue::Overlay));
        }
        joined.push(part);
    }
    joined
}

fn paths(report: &Report) -> String {
    match report.paths {
        Some((_, _, 0, 0)) => "No change".to_owned(),
        Some((_, _, added, removed)) => format!("+{added} · −{removed}"),
        None => "—".to_owned(),
    }
}

fn took(report: &Report) -> String {
    report
        .built_in
        .map_or_else(|| "—".to_owned(), |took| units::running(took.as_secs()))
}

/// What became of the build, `—` when it was not kept.
pub fn outcome(fate: Option<Fate>) -> String {
    match fate {
        Some(Fate::Left) => "Not switched",
        Some(Fate::Switched) => "Switched",
        Some(Fate::Boot) => "Set for reboot",
        None => "—",
    }
    .to_owned()
}

/// `0b09bd1d`, or `0b09bd1d · changed` when files differed from the commit.
pub fn revision(revision: Option<&Revision>) -> String {
    revision.map_or_else(
        || "—".to_owned(),
        |revision| {
            let id: String = revision.id.chars().take(8).collect();
            if revision.changed {
                format!("{id} · changed")
            } else {
                id
            }
        },
    )
}

/// The generation the build was compared with, or its closure's store name once no generation
/// links to it.
pub fn compared(report: &Report, generation: Option<u64>) -> String {
    generation.map_or_else(
        || short(&report.baseline),
        |generation| format!("Generation {generation}"),
    )
}

/// A store path's name without the hash: `…-nixos-system-thor-26.11`.
fn short(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    match name.split_once('-') {
        Some((_, rest)) => format!("…-{rest}"),
        None => name,
    }
}

pub fn output(report: &Report) -> String {
    short(&report.output)
}

pub struct Row {
    /// Its place among all saved.
    pub index: usize,
    /// `12m ago`.
    pub ago: String,
    pub at: String,
    pub target: &'static str,
    pub changes: Vec<(String, Hue)>,
    /// The package that broke, after what failed.
    pub package: Option<String>,
    pub delta: (String, Ink),
    pub picked: bool,
}

pub struct Group {
    pub heading: &'static str,
    pub rows: Vec<Row>,
}

pub struct ServiceLine {
    pub action: &'static str,
    pub hue: Hue,
    pub units: String,
}

/// The picked build, beside the list.
pub enum Side {
    Built(BuiltSide),
    Failed(FailedSide),
}

pub struct BuiltSide {
    pub delta: (String, Ink),
    pub range: Option<String>,
    pub facts: Vec<Fact>,
    /// Said when its output is gone from the store.
    pub gone: Option<&'static str>,
    pub services: Vec<ServiceLine>,
    /// Said in place of services when there are none, or they could not be told.
    pub no_services: Option<String>,
    /// The warnings card's title and words.
    pub warnings: Option<(String, &'static str)>,
}

pub struct HistoryView {
    pub overline: String,
    /// `Kept` and `50 per target`, with something saved.
    pub status: Option<(&'static str, String)>,
    pub tabs: Vec<(Option<Target>, &'static str, usize)>,
    pub tab: usize,
    pub query: String,
    pub placeholder: &'static str,
    pub columns: [&'static str; 4],
    pub groups: Vec<Group>,
    /// Said in place of the list when the filter keeps nothing.
    pub nothing: Option<&'static str>,
    pub side: Option<Side>,
    pub open: &'static str,
}

/// The warnings card's title and words, `None` for no warnings.
pub fn warned(count: usize) -> Option<(String, &'static str)> {
    (count > 0).then(|| {
        (
            plural(count, "warning", "warnings"),
            if count == 1 {
                "nix printed this while evaluating. Open the build to read it."
            } else {
                "nix printed these while evaluating. Open the build to read them."
            },
        )
    })
}

/// How many of `builds` finished, and how many failed.
fn tally(builds: &[Entry]) -> (usize, usize) {
    let failed = builds
        .iter()
        .filter(|entry| matches!(entry, Entry::Failed(_)))
        .count();
    (builds.len() - failed, failed)
}

fn side(saved: &Saved) -> BuiltSide {
    let report = &saved.report;
    let (services, no_services) = match &report.operational_impact {
        Ok(lines) => {
            let groups = service_impact(lines);
            let shown: Vec<_> = groups
                .iter()
                .map(|group| ServiceLine {
                    action: group.action.label(),
                    hue: group.action.hue(),
                    units: group
                        .units
                        .iter()
                        .map(|unit| unit.name.as_str())
                        .collect::<Vec<_>>()
                        .join(" · "),
                })
                .collect();
            let none = shown
                .is_empty()
                .then(|| "A switch would touch no services.".to_owned());
            (shown, none)
        }
        Err(error) => (
            Vec::new(),
            Some(format!("Impact analysis unavailable: {error}")),
        ),
    };
    BuiltSide {
        delta: delta(report),
        range: range(report),
        facts: vec![
            ("Paths", paths(report), false),
            ("Built", when(saved.built_at), false),
            ("Took", took(report), false),
            ("Outcome", outcome(saved.fate), false),
            ("Revision", revision(report.revision.as_ref()), true),
            ("Compared with", compared(report, saved.generation), false),
            ("Output", output(report), true),
        ],
        gone: (!saved.in_store)
            .then_some("No longer in the Nix store. Its changes stay readable here."),
        services,
        no_services,
        warnings: warned(report.warnings.len()),
    }
}

/// The History screen at `now`, in Unix seconds.
pub fn view(history: &History, now: i64) -> HistoryView {
    let builds = history.builds();
    let mut tabs = vec![(None, "All", builds.len())];
    tabs.extend(TARGETS.iter().map(|target| {
        let count = builds
            .iter()
            .filter(|entry| entry.target() == *target)
            .count();
        (Some(*target), target.name(), count)
    }));
    let tab = tabs
        .iter()
        .position(|(target, _, _)| *target == history.tab)
        .unwrap_or(0);
    let today = local(now).map(|at| at.date_naive());
    let picked = history.picked();
    let mut groups: Vec<Group> = Vec::new();
    for index in history.listed() {
        let entry = &builds[index];
        let heading = match (local(entry.at()), today) {
            (Some(built), Some(today)) => day(built.date_naive(), today),
            _ => "Earlier",
        };
        if groups.last().is_none_or(|group| group.heading != heading) {
            groups.push(Group {
                heading,
                rows: Vec::new(),
            });
        }
        if let Some(group) = groups.last_mut() {
            let (changes, package, delta) = match entry {
                Entry::Built(saved) => (counts(&saved.report), None, delta(&saved.report)),
                Entry::Failed(failed) => (
                    vec![(failed_title(failed.failure.phase).to_owned(), Hue::Red)],
                    failed::package(&failed.failure),
                    ("—".to_owned(), Ink::Muted),
                ),
            };
            group.rows.push(Row {
                index,
                ago: units::ago(now - entry.at()),
                at: when(entry.at()),
                target: entry.target().name(),
                changes,
                package,
                delta,
                picked: picked == Some(index),
            });
        }
    }
    let overline = if builds.is_empty() {
        history.host.clone()
    } else {
        let (saved, failed) = tally(builds);
        let saved = plural(saved, "saved build", "saved builds");
        if failed > 0 {
            format!("{} · {saved} · {failed} failed", history.host)
        } else {
            format!("{} · {saved}", history.host)
        }
    };
    HistoryView {
        overline,
        status: (!builds.is_empty()).then(|| ("Kept", format!("{KEEP} per target"))),
        tabs,
        tab,
        query: history.query.clone(),
        placeholder: "Filter by package",
        columns: ["Built", "Target", "Changes", "Closure"],
        nothing: groups.is_empty().then_some("Nothing matches the filter"),
        groups,
        side: picked.map(|index| match &builds[index] {
            Entry::Built(saved) => Side::Built(side(saved)),
            Entry::Failed(failed) => Side::Failed(failed::side(failed)),
        }),
        open: "Open build",
    }
}

/// Home's History card: how many builds are saved and failed, and how long since the last.
pub fn card(history: Option<&History>, now: i64) -> (String, Option<String>) {
    const TARGETS_SAVED: &str = "NixOS and Home Manager";
    match history.map(|history| &history.shelf) {
        Some(Shelf::Read(builds)) => {
            let (saved, failed) = tally(builds);
            let saved = plural(saved, "saved build", "saved builds");
            let newest = builds.iter().max_by_key(|entry| entry.at());
            (
                if failed > 0 {
                    format!("{saved} · {failed} failed")
                } else {
                    format!("{saved} · {TARGETS_SAVED}")
                },
                newest.map(|entry| {
                    let ago = units::ago(now - entry.at());
                    match entry {
                        Entry::Built(_) => format!("Last saved {ago}"),
                        Entry::Failed(_) => format!("Last build failed {ago}"),
                    }
                }),
            )
        }
        Some(Shelf::Unread(Unread::Locked)) => {
            (TARGETS_SAVED.to_owned(), Some("Keyring locked".to_owned()))
        }
        _ => (TARGETS_SAVED.to_owned(), None),
    }
}

/// The opened build's header and its line of facts.
pub struct OpenedView {
    pub overline: String,
    pub title: String,
    pub facts: Vec<Fact>,
    /// Whether its output is still in the store, and saying so.
    pub store: (bool, &'static str),
}

pub fn opened(opened: &OpenedBuild, now: i64) -> OpenedView {
    let report = &opened.review.report;
    OpenedView {
        overline: format!("Saved build · {}", when(opened.built_at)),
        title: format!(
            "{} · built {}",
            report.target.name(),
            units::ago(now - opened.built_at)
        ),
        facts: vec![
            ("Built", when(opened.built_at), false),
            ("Took", took(report), false),
            ("Outcome", outcome(opened.fate), false),
            ("Revision", revision(report.revision.as_ref()), true),
            ("Compared with", compared(report, opened.generation), false),
            ("Output", output(report), true),
        ],
        store: if opened.in_store {
            (true, "Still in the store")
        } else {
            (false, "No longer in the store")
        },
    }
}

#[cfg(test)]
#[path = "saved_test.rs"]
mod tests;
