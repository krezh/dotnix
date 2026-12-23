//! The tabs over the history, each keeping only some of it.

use super::{class::Class, entry::Entry};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Filter {
    #[default]
    All,
    Pinned,
    Text,
    Links,
    Code,
    Colors,
    Images,
    Files,
}

pub(super) const FILTERS: [Filter; 8] = [
    Filter::All,
    Filter::Pinned,
    Filter::Text,
    Filter::Links,
    Filter::Code,
    Filter::Colors,
    Filter::Images,
    Filter::Files,
];

impl Filter {
    pub(super) fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Pinned => "Pinned",
            Filter::Text => "Text",
            Filter::Links => "Links",
            Filter::Code => "Code",
            Filter::Colors => "Colors",
            Filter::Images => "Images",
            Filter::Files => "Files",
        }
    }

    pub(super) fn admits(self, entry: &Entry) -> bool {
        match self {
            Filter::All => true,
            Filter::Pinned => entry.pinned,
            Filter::Text => entry.class == Class::Text,
            Filter::Links => entry.class == Class::Link,
            Filter::Code => entry.class == Class::Code,
            Filter::Colors => entry.class == Class::Color,
            Filter::Images => entry.class == Class::Picture,
            Filter::Files => entry.class == Class::Files,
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
            Filter::Text => ("clipboard-text", "No text yet", "Text you copy shows here."),
            Filter::Links => (
                "clipboard-link",
                "No links yet",
                "Links you copy show here.",
            ),
            Filter::Code => ("clipboard-code", "No code yet", "Code you copy shows here."),
            Filter::Colors => (
                "clipboard-color",
                "No colors yet",
                "Colors you copy show here.",
            ),
            Filter::Images => (
                "clipboard-image",
                "No images yet",
                "Images you copy show here.",
            ),
            Filter::Files => (
                "clipboard-files",
                "No files yet",
                "Files you copy show here.",
            ),
        }
    }
}
