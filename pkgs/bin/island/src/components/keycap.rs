//! Keys drawn as caps standing up off what they sit on, side by side, such as the keys of a
//! shortcut; at a row's size, or larger where they are what a view is about.

use std::path::PathBuf;

use crate::panel::SharedString;

pub enum Keycap {
    /// A modifier such as Super, its word quieter than a key's.
    Held(SharedString),
    /// A key by its name or symbol, such as `Q`, `Esc` or `←↑↓→`.
    Key(SharedString),
    /// A glyph in place of the key's name, such as a speaker for a volume key, named by its tip.
    Glyph(PathBuf, SharedString),
    /// A glyph before the key's words, such as a mouse's beside `Scroll`.
    Labelled(PathBuf, SharedString),
    /// An ellipsis between the caps on either side, a run of keys from one to the other.
    Through,
}

/// A row of caps.
pub type Keys = Vec<Keycap>;
