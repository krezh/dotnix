//! What a tooltip shows: plain lines, or a heading over an agenda of timed rows. The frontend
//! draws it.

use crate::panel::SharedString;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tooltip {
    /// One line per line of the text, all alike.
    Text(SharedString),
    /// A heading, a rule, then rows each with a time in a column, a color bar and what is on.
    Agenda {
        heading: SharedString,
        rows: Vec<AgendaRow>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgendaRow {
    pub time: SharedString,
    pub color: u32,
    pub title: SharedString,
    /// A small tag after the title, such as `now`.
    pub tag: Option<SharedString>,
    /// A dimmer line under the title.
    pub detail: Option<SharedString>,
}

impl Tooltip {
    pub fn text(text: impl Into<SharedString>) -> Self {
        Self::Text(text.into())
    }

    pub fn is_empty(&self) -> bool {
        match self {
            Self::Text(text) => text.is_empty(),
            Self::Agenda { heading, rows } => heading.is_empty() && rows.is_empty(),
        }
    }
}
