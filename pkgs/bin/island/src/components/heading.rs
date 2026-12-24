//! A section's name over what it holds, ending in what acts on all of it: a chip, a + that opens a
//! place to add to it, and a check box turning it on and off.

use std::path::PathBuf;

use crate::{
    components::{chip::Chip, tick::Tick},
    panel::{Handler, SharedString},
};

pub struct Heading {
    pub title: SharedString,
    pub chip: Option<Chip>,
    pub add: Option<AddButton>,
    pub tick: Option<Tick>,
}

/// A + that turns into a ✕ while what it opens is open.
pub struct AddButton {
    pub glyph: Option<PathBuf>,
    pub label: SharedString,
    pub open: bool,
    pub on_click: Handler,
}

impl Heading {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            chip: None,
            add: None,
            tick: None,
        }
    }
}
