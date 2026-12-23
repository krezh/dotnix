//! A line of colors to pick one from, the chosen one ringed.

use crate::panel::{Handler, SharedString};

pub struct Swatches {
    pub colors: Vec<Swatch>,
    pub selected: Option<usize>,
}

pub struct Swatch {
    pub color: u32,
    /// Its name, as its tooltip.
    pub label: SharedString,
    pub on_click: Handler,
}
