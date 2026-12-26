//! The tabs over the history, each keeping only some of it.

use super::{class::Class, entry::Entry};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Filter {
    #[default]
    All,
    Pinned,
    Content(Class),
}

pub(super) use super::details::FILTERS;

impl Filter {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Pinned => "Pinned",
            Self::Content(class) => class.details().tab,
        }
    }

    pub(super) fn admits(self, entry: &Entry) -> bool {
        match self {
            Self::All => true,
            Self::Pinned => entry.pinned,
            Self::Content(class) => entry.class == class,
        }
    }

    /// Shown when it keeps nothing and nothing is typed: a glyph, a title and a line under it.
    pub(super) fn empty(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Filter::All => (
                "clipboard",
                "Nothing copied yet",
                "What you copy shows here.",
            ),
            Filter::Pinned => (
                "clipboard-pin",
                "Nothing pinned yet",
                "What you pin is kept here.",
            ),
            Self::Content(class) => {
                let details = class.details();
                (details.glyph.0, details.empty.0, details.empty.1)
            }
        }
    }
}

#[cfg(test)]
#[path = "filter_test.rs"]
mod tests;
