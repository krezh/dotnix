//! The screens island can set the brightness of: a laptop's backlight through logind, and monitors
//! over DDC/CI. Each is named after its connector as the compositor names it, such as `DP-1`.
//!
//! The kernel announces every backlight change, wherever it came from; DDC/CI announces nothing, so a
//! monitor's level is as island last read or set it.
mod backlight;
mod connector;
mod ddc;
mod i2c;
mod screen;

pub(super) use connector::{connectors, is_plugged};
pub(super) use screen::{Screen, find};
