//! A feature implements [`Feature`] and is listed once in `registry.rs`; nothing else names it.

pub mod ai;
pub mod audio;
pub mod battery;
pub mod bluetooth;
pub mod brightness;
pub mod caffeine;
pub mod clipboard;
pub mod clock;
pub mod controller;
pub mod disk;
pub mod downloads;
pub mod gotify;
pub mod headset;
pub mod idle;
pub mod keybinds;
pub mod launcher;
pub mod media;
pub mod molt;
pub mod network;
pub mod notice;
pub mod notifications;
pub mod osd;
pub mod power;
pub mod reminders;
pub mod session;
pub mod switcher;
pub mod system;
pub mod tray;
pub mod which_key;
pub mod workspaces;
pub mod zowie;

mod current;
mod feature;
mod feed;
mod instance;
mod islands;
mod panel_cx;
mod registry;
mod suggestion;
mod widget_cx;

pub use battery::Battery;
pub use current::{Current, settings_of};
pub use feature::{
    AnyLocal, Dashboard, Feature, GlyphSpec, IslandInfo, Local, Outcome, Reads, Surface, reads,
};
pub use feed::{Feed, Refreshed, Wake, parse_settings};
pub use instance::{AnyFeature, Arrivals, Features};
pub use islands::{Frontend, Islands};
pub use osd::Osd;
pub use panel_cx::PanelCx;
pub use registry::*;
pub use suggestion::Suggestion;
pub use widget_cx::WidgetCx;
