//! What a space shows while it has nothing in it: a glyph over a title and a line or two saying
//! what to do, with a button to do it, all centred in the space it is given, such as a list with
//! nothing to list yet.

use std::path::PathBuf;

use crate::{
    panel::{Handler, SharedString},
    ui::INSET,
};

/// The room a panel with nothing else in it keeps, so every one looks the same.
pub const PANEL_W: f32 = 760.0 - 2.0 * INSET;
pub const PANEL_H: f32 = 120.0;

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
    /// At least this wide, for one that decides how wide its panel is.
    pub min_width: Option<f32>,
}

impl EmptyView {
    /// Without a button and as tall as what it shows.
    pub fn new(
        glyph: Option<PathBuf>,
        title: impl Into<SharedString>,
        text: impl Into<SharedString>,
    ) -> Self {
        Self {
            glyph,
            tint: None,
            title: title.into(),
            text: text.into(),
            action: None,
            height: None,
            min_width: None,
        }
    }

    pub fn high(self, height: f32) -> Self {
        Self {
            height: Some(height),
            ..self
        }
    }
}
