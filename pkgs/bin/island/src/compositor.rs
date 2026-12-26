//! A new compositor implements [`Compositor`] and is listed once in `registry.rs`; the rest of
//! island only sees [`Snapshot`](crate::wm::Snapshot), [`windows`] and [`backend`].

mod backend;
mod hyprland;
mod registry;
mod umbriel;
mod windows;

pub use backend::{Backend, Compositor, backend};
pub use registry::start;
pub(crate) use umbriel::umbriel_ipc;
pub use windows::{on_change, windows};
