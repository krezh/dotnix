//! What a space shows while it has nothing in it: a glyph over a title and a line or two saying
//! what to do, with a button to do it, all centred in the space it is given, such as a list with
//! nothing to list yet.

use std::path::PathBuf;

use crate::panel::{Handler, SharedString};

pub struct EmptyAction {
    pub label: SharedString,
    pub glyph: Option<PathBuf>,
    pub on_click: Handler,
}

pub struct EmptyView {
    pub glyph: Option<PathBuf>,
    /// The glyph in this color on a tile tinted in it, as a header's lead shows it; plain
    /// otherwise.
    pub tint: Option<u32>,
    pub title: SharedString,
    /// Wraps onto more lines, each centred; left out when empty.
    pub text: SharedString,
    pub action: Option<EmptyAction>,
    /// Centred down this much; otherwise as tall as what it shows.
    pub height: Option<f32>,
}
