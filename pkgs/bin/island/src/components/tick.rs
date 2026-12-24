//! A check box, such as whether something shows.

use crate::panel::{Handler, SharedString};

pub struct Tick {
    pub on: bool,
    /// Its own, filling it while on and outlining it while off, such as a calendar's; otherwise
    /// the accent.
    pub color: Option<u32>,
    /// What it switches, as its tooltip.
    pub label: SharedString,
    /// `None` when it cannot change.
    pub on_click: Option<Handler>,
}
