//! A few choices side by side, picked in place and lit while picked: one of them, or any number,
//! as their handlers have it; or, when each needs explaining, as rows in a sunken list. For one of
//! many, use a dropdown.

use crate::panel::{Handler, SharedString};

pub struct Picks {
    pub share: Share,
    pub picks: Vec<Pick>,
}

#[derive(Clone, PartialEq)]
pub enum Share {
    /// As wide as each other, sharing one line.
    Even,
    /// As wide as their words, wrapping onto more lines.
    Words,
    /// A row each, down a sunken list.
    Rows(Rows),
}

#[derive(Clone, PartialEq)]
pub struct Rows {
    /// Tells one list from the next in its place, which then rises in.
    pub id: SharedString,
    /// Any number may be picked, so each has a check box; otherwise the picked row is raised, and
    /// slides to the next one picked.
    pub many: bool,
    /// Each detail is under its label rather than beside it, for a list with little room.
    pub under: bool,
    pub min_width: Option<f32>,
}

pub struct Pick {
    pub label: SharedString,
    /// Fainter, after the label, such as what a default is or what a row's label means.
    pub detail: SharedString,
    pub picked: bool,
    pub on_click: Handler,
}
