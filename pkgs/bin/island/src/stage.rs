//! An island without its drawing: everything a frontend shows and animates, so each frontend only
//! draws it and feeds it input.

mod morph;
mod motion;
mod panel;
mod perch;
mod pieces;
pub mod report;
mod room;
#[allow(clippy::module_inception)]
mod stage;
mod stance;

pub use morph::{Morph, Shape};
pub use motion::{
    CONTENT_DRIFT, CONTENT_IN, CONTENT_OUT, FOLD_SPRING, GROW_SPRING, SHAPE_SPRING, glide,
};
pub use panel::{COLLAPSED_LAYER, Grab, LAYERS, Mode, Panel};
pub use perch::Perches;
#[cfg(test)]
pub use pieces::View;
pub use pieces::{
    BAR_BACK, COUNT_H, COUNT_W, GAP as PIECE_GAP, MOST, Pieces, RADIUS as PIECE_RADIUS,
    TURN as PIECE_TURN, WORDS, Wanted,
};
pub use room::{COLLAPSED_H, PANEL_ROOM, SURFACE_H, SURFACE_W};
pub use stage::{Stage, collapsed_width};
pub use stance::{SWITCH_OFF, Stance};
