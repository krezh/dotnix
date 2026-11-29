//! A value from 0 to 1 that can be dragged, optionally with a live level over its fill. Hovering
//! one that can be dragged grows a handle out of its fill's end; holding it grows a little more.
//! A large one carries its glyph, name and amount inside it instead, light over the empty track and
//! dark over the fill. Or a row of bars at their own levels, lit up to the value, such as a live
//! spectrum used as a seek bar.

use std::{path::PathBuf, rc::Rc};

use crate::panel::SharedString;

use crate::{
    panel::{Point, Ui},
    spring::SpringConfig,
};

pub type OnChange = Rc<dyn Fn(f32, &mut dyn Ui)>;

pub const FILL_SPRING: SpringConfig = SpringConfig::new(420.0, 41.0, 1.0);
pub const TRACK_H: f32 = 10.0;
pub const THIN_H: f32 = 4.0;
pub const HIT_H: f32 = 16.0;
/// The handle sticks out 4 px past each side of the track while hovered, 5 px while held.
pub const HANDLE_W: f32 = 4.0;
pub const HOVER_H: f32 = TRACK_H + 8.0;
pub const HELD_H: f32 = TRACK_H + 10.0;
/// The furthest a pull past either end stretches the track.
pub const STRETCH_REACH: f32 = 24.0;

/// What a large slider shows inside itself.
#[derive(Clone)]
pub struct SliderLabel {
    pub glyph: Option<PathBuf>,
    pub label: SharedString,
    pub amount: SharedString,
}

/// A slider drawn as a row of bars rising to their levels, lit up to its value with a line there,
/// such as a live spectrum used as a seek bar.
pub struct Bars {
    pub levels: Vec<f32>,
    /// How far the bars have settled into one dimmer color with no line, 0 to 1, for one that
    /// shows no value.
    pub unlit: f32,
    /// Where the pointer is along it, from 0 to 1, what it would pick there, shown over it, and
    /// how far that has risen in, 0 to 1.
    pub pointer: Option<(f32, SharedString, f32)>,
    /// Told where the pointer is.
    pub on_point: Option<Point>,
}

pub struct Slider {
    pub value: f32,
    pub color: u32,
    /// Dims the fill and draws a live level over it, as a share of the value: 1 reaches the end
    /// of the fill.
    pub signal: Option<f32>,
    pub on_change: Option<OnChange>,
    /// Makes it large, carrying these inside it.
    pub label: Option<SliderLabel>,
    /// A thin line only showing how far along something is, such as progress, with no room kept
    /// round it for the pointer.
    pub thin: bool,
    /// Drawn as bars instead of a track.
    pub bars: Option<Bars>,
}
