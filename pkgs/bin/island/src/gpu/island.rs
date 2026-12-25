//! One island drawn with wgpu: a [`Stage`], its layer surface, and its bar.

#![forbid(unsafe_code)]

mod bar;
mod changes;
mod compose;
mod flight;
mod frame;
mod keys;
mod layout;
mod menu;
mod mode;
mod pace;
mod panel;
mod pieces;
mod pointer;
mod portrait;
mod press;
mod scroll;
mod sizes;
mod state;
mod surface;
mod tip;
mod ui;

pub use pointer::Cursor;
pub use scroll::PIXELS_PER_NOTCH;
pub use state::Island;
