//! Rows of one line in one card, parted by hairlines, each opening in place to show what it holds,
//! such as accounts with their settings. How far each is open, and in, is for its owner to move.

use crate::{
    components::{item::Item, tick::Tick},
    panel::{Block, Chip, Handler, SharedString},
};

/// From a card's edge in to what its open rows hold.
pub const HELD_INSET: f32 = 12.0;

pub struct Accordion {
    pub width: f32,
    pub rows: Vec<Row>,
}

pub struct Row {
    pub id: SharedString,
    /// How much of its height shows, 0 to 1, as it comes in or goes.
    pub shown: f32,
    pub kind: Kind,
}

pub enum Kind {
    Opens(Opens),
    /// Only a line, such as a setting for all the rows.
    Line(Item),
}

pub struct Opens {
    pub lead: Option<Lead>,
    pub title: SharedString,
    pub title_color: Option<u32>,
    pub chip: Option<Chip>,
    /// How it stands, at its end, in the color.
    pub state: (SharedString, u32),
    pub on_click: Handler,
    /// Its chevron turned up, for one open or opening.
    pub up: bool,
    /// How far open, 0 to 1.
    pub open: f32,
    /// Under the line; may be left empty while closed.
    pub held: Vec<Block>,
}

pub enum Lead {
    Tick(Tick),
    /// A couple of letters on a tile, both in the color, such as a country's code.
    Tag(SharedString, u32),
}

/// Blocks opening in place on their own, such as a form a button opens, or opening in place of
/// others, such as a form for what those show.
#[derive(Default)]
pub struct Unfolding {
    pub width: f32,
    /// How far open, 0 to 1.
    pub open: f32,
    /// Kept clear under them, folding with them.
    pub below: f32,
    pub blocks: Vec<Block>,
    /// Shown while closed, making way as the blocks open where they were.
    pub over: Vec<Block>,
}
