//! A few choices side by side, picked in place and lit while picked: one of them, or any number,
//! as their handlers have it. For one of many, use a dropdown.

use crate::panel::{Handler, SharedString};

pub struct Picks {
    pub share: Share,
    pub picks: Vec<Pick>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Share {
    /// As wide as each other, sharing one line.
    Even,
    /// As wide as their words, wrapping onto more lines.
    Words,
}

pub struct Pick {
    pub label: SharedString,
    /// Fainter, after the label, such as what a default is.
    pub detail: SharedString,
    pub picked: bool,
    pub on_click: Handler,
}
