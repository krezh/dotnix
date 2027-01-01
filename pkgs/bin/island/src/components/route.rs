//! Something on its way through a series of steps, each a raised card in a row under a header:
//! reached, under way, failed, not yet or skipped, with how long it took, what it is doing and
//! how far it has come, such as a build through its steps.

use crate::{
    panel::{Handler, SharedString},
    tooltip::Tooltip,
};

/// How tall a step's card is.
pub const ROUTE_H: f32 = 78.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StopState {
    Reached,
    Pending,
    NotYet,
    /// Stopped there, such as a build that failed.
    Failed,
    /// Never reached, since one before it failed.
    Skipped,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Progress {
    Empty,
    /// Shares of the whole finished and under way.
    Share {
        done: f32,
        running: f32,
    },
    /// Under way with no way to say how far.
    Unknown,
    /// A notch for each part, `done` of them passed.
    Notches {
        done: usize,
        total: usize,
    },
}

pub struct Stop {
    pub label: SharedString,
    pub state: StopState,
    /// How long it took or has taken.
    pub time: SharedString,
    /// Such as `~1m left`; empty when that cannot be said.
    pub left: SharedString,
    pub detail: SharedString,
    pub progress: Progress,
    /// How many warnings it raised, and what pressing their count does.
    pub warnings: Option<(SharedString, Option<Handler>)>,
    pub tip: Option<Tooltip>,
    pub on_click: Option<Handler>,
    /// What it shows is the one on screen.
    pub selected: bool,
}
