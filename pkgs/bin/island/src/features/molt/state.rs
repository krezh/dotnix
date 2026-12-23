use molt_core::{
    build::{
        Target,
        flow::{Build, Stage},
    },
    report::flow::Review,
};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::units::plural;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub incoming: u32,
    pub local: u32,
    #[serde(default)]
    pub vcs: String,
    #[serde(default)]
    pub upstream: String,
    /// Newest incoming commits first; may be fewer than `incoming`.
    #[serde(default)]
    pub commits: Vec<Commit>,
    /// The pull requests molt watches; absent before molt had a watchlist.
    #[serde(default)]
    pub watchlist: Option<Watchlist>,
}

impl Report {
    fn ready(&self) -> usize {
        self.watchlist
            .as_ref()
            .map_or(0, |watchlist| watchlist.ready)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Watchlist {
    pub total: usize,
    pub ready: usize,
    #[serde(default)]
    pub prs: Vec<WatchedPr>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchedPr {
    pub pr_number: u64,
    pub repo: String,
    pub title: String,
    /// Reached the branch the system follows.
    pub ready: bool,
    /// `open`, `merged` or `closed`.
    pub state: String,
    #[serde(default)]
    pub merge_commit: Option<String>,
    #[serde(default)]
    pub branches: Vec<Branch>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Branch {
    pub name: String,
    pub reached: bool,
    /// `reached`, `pending` or `open`.
    pub status: String,
    /// Commits the branch still has to take in before it has the pull request.
    #[serde(default)]
    pub ahead_by: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commit {
    pub id: String,
    pub author: String,
    /// Unix seconds.
    pub time: i64,
    pub summary: String,
}

/// A screen, shared with what was published until it changes, so publishing copies none of them.
pub type Screen<T> = Option<Arc<T>>;

/// The screen to change, copied first if what was published still shares it.
pub(super) fn changing<T: Clone>(screen: &mut Screen<T>) -> Option<&mut T> {
    screen.as_mut().map(Arc::make_mut)
}

fn same<T>(a: &Screen<T>, b: &Screen<T>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Updates {
    pub report: Option<Report>,
    pub checking: bool,
    /// The check under way was asked for, by Check now or a right-click, rather than due; only
    /// then does the energy border run round the button and the widget.
    pub refreshing: bool,
    pub error: Option<String>,
    /// Unix seconds of the last check attempt.
    pub checked_at: Option<u64>,
    /// Molt's Home, read when the panel opens.
    pub home: Screen<molt_core::home::flow::Home>,
    /// Molt's Inputs, read when it opens, kept after so its undo outlives the screen.
    pub inputs: Screen<molt_core::inputs::flow::Inputs>,
    pub watchlist: Screen<molt_core::watchlist::flow::Watchlist>,
    pub search: Screen<molt_core::search::flow::Search>,
    pub cleanup: Screen<molt_core::cleanup::flow::Cleanup>,
    /// The latest build, kept once it ends so its failure or report stays to see.
    pub build: Screen<molt_core::build::flow::Build>,
    /// What the latest successful build changes, and switching to it.
    pub review: Screen<molt_core::report::flow::Review>,
    pub notes: Screen<molt_core::report::notes::Notes>,
    /// The saved and failed builds, read when Home or History opens, and the one opened.
    pub history: Screen<super::saved::History>,
    /// The build whose end has been seen, so its droplet melts back into the bar.
    pub seen_build: u64,
    /// The latest switch's end has been seen.
    pub seen_activation: bool,
}

impl Updates {
    pub(super) fn incoming(&self) -> u32 {
        self.report.as_ref().map_or(0, |report| report.incoming)
    }

    pub(super) fn ready(&self) -> usize {
        self.report.as_ref().map_or(0, Report::ready)
    }

    pub(super) fn summary(&self) -> String {
        let incoming = Some(self.incoming())
            .filter(|incoming| *incoming > 0)
            .map(|incoming| plural(incoming, "incoming change", "incoming changes"));
        let ready = Some(self.ready())
            .filter(|ready| *ready > 0)
            .map(|ready| format!("{} ready", plural(ready, "watched PR", "watched PRs")));
        match (incoming, ready) {
            (None, None) => "Up to date".to_owned(),
            (Some(one), None) | (None, Some(one)) => one,
            (Some(incoming), Some(ready)) => format!("{incoming} · {ready}"),
        }
    }

    /// The switch, while it runs and until its end is seen.
    pub(super) fn switch_shown(&self) -> Option<&Review> {
        self.review.as_deref().filter(|review| {
            review.activation.is_some() && (review.activating() || !self.seen_activation)
        })
    }

    pub(super) fn forget_review(&mut self) {
        if self
            .review
            .as_ref()
            .is_some_and(|review| review.activating())
        {
            return;
        }
        self.review = None;
        if let Some(build) = &self.build
            && matches!(build.stage, Stage::Ready(_))
        {
            self.seen_build = build.generation;
        }
        if let Some(home) = changing(&mut self.home) {
            home.reviewed.clear();
        }
    }

    /// Whether nothing changed since `published`: no screen touched and nothing else different.
    pub(super) fn unchanged(&self, published: &Self) -> bool {
        same(&self.home, &published.home)
            && same(&self.inputs, &published.inputs)
            && same(&self.watchlist, &published.watchlist)
            && same(&self.search, &published.search)
            && same(&self.cleanup, &published.cleanup)
            && same(&self.build, &published.build)
            && same(&self.review, &published.review)
            && same(&self.notes, &published.notes)
            && same(&self.history, &published.history)
            && self.report == published.report
            && self.checking == published.checking
            && self.refreshing == published.refreshing
            && self.error == published.error
            && self.checked_at == published.checked_at
            && self.seen_build == published.seen_build
            && self.seen_activation == published.seen_activation
    }

    /// The build, while it runs and until its end is seen.
    pub(super) fn build_shown(&self) -> Option<&Build> {
        self.build.as_deref().filter(|build| {
            matches!(build.stage, Stage::Running) || self.seen_build != build.generation
        })
    }

    /// What the droplet shows and the panel opens on: a switch first, then the build.
    pub(super) fn underway(&self) -> Option<Target> {
        match self.switch_shown() {
            Some(review) => Some(review.report.target),
            None => self.build_shown().map(|build| build.target),
        }
    }
}

#[cfg(test)]
#[path = "state_test.rs"]
mod tests;
