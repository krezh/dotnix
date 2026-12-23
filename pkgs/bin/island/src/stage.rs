//! An island without its drawing: everything a frontend shows and animates, so each frontend only
//! draws it and feeds it input.

mod morph;
mod motion;
mod panel;
mod perch;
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
pub use room::{COLLAPSED_H, PANEL_ROOM, SURFACE_H, SURFACE_W};
pub use stage::{Stage, collapsed_width};
pub use stance::{SWITCH_OFF, Stance};
