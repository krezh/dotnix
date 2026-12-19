//! An island without its drawing: everything a frontend shows and animates, so each frontend only
//! draws it and feeds it input.

mod morph;
mod motion;
mod panel;
mod perch;
pub mod report;
#[allow(clippy::module_inception)]
mod stage;
mod stance;

pub use morph::{Morph, Shape};
pub use motion::{
    CONTENT_DRIFT, CONTENT_IN, CONTENT_OUT, FOLD_SPRING, GROW_SPRING, SHAPE_SPRING, glide,
};
pub use panel::{COLLAPSED_LAYER, Grab, LAYERS, Mode, Panel};
pub use perch::Perches;
pub use stage::{Stage, collapsed_width};
pub use stance::{SWITCH_OFF, Stance};

pub const COLLAPSED_H: f32 = 38.0;

/// Room for panels wider than the bar, such as a list beside text to read.
pub const PANEL_ROOM: f32 = 1240.0;
/// Room for the panels; droplets splitting off the bar may reach past it to the screen's edge.
pub const SURFACE_W: f32 = 1640.0;
pub const SURFACE_H: f32 = 1000.0;
