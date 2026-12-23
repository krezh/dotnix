//! A new compositor implements [`Compositor`] and is listed once in `registry.rs`; the rest of
//! island only sees [`Snapshot`](crate::wm::Snapshot), [`windows`] and [`backend`], and
//! [`hyprctl`] for what only Hyprland can answer.

mod backend;
pub mod hyprctl;
mod hyprland;
mod hyprland_binds;
mod hyprland_session;
mod registry;
mod umbriel;
mod umbriel_binds;
pub(crate) mod umbriel_ipc;
mod umbriel_session;
mod windows;

pub use backend::{Backend, Compositor, backend};
pub use registry::start;
pub use windows::{on_change, windows};
