//! Separate pieces of the island's glass down a column, each holding its own blocks: the first is
//! the bar grown into it, the others split off it and melt back. How they move is the stage's.

use crate::{
    panel::{Block, SharedString},
    ui::TIGHT_INSET,
};

/// The most one takes across; what it holds wraps to that.
pub const WIDEST: f32 = 520.0;

pub struct Piece {
    /// Keeps it the same piece as what it holds changes.
    pub id: SharedString,
    pub blocks: Vec<Block>,
    /// How wide it is; as wide as what it holds when none, up to [`WIDEST`].
    pub width: Option<f32>,
    /// Between its edge and what it holds.
    pub pad: f32,
    /// One of many that come after each other, the newest first: past the most shown at once they
    /// wait in a count below. Any other stands above them and always shows.
    pub queues: bool,
}

impl Piece {
    /// One standing above those that queue.
    pub fn new(id: impl Into<SharedString>, blocks: Vec<Block>) -> Self {
        Self {
            id: id.into(),
            blocks,
            width: None,
            pad: TIGHT_INSET,
            queues: false,
        }
    }

    /// Holding one block that fills it, such as a frame lit on its glass.
    pub fn filled(id: impl Into<SharedString>, block: Block) -> Self {
        Self {
            pad: 0.0,
            ..Self::new(id, vec![block])
        }
    }
}
