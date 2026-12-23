//! Generated configuration files that differ between the active and the reviewed closure: a
//! NixOS system's `etc` plus each Home Manager user's `home-files`, or a standalone Home Manager
//! generation's `home-files`.
//!
//! Store paths are normalised before comparing, so a file that only points at rebuilt
//! dependencies is set aside instead of listed as a configuration change.

mod compare;
mod diff;

pub use compare::{ConfigChange, ConfigContent, ConfigDiff, DiffLine, DiffLineKind, compare};
