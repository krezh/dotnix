//! The screensaver: waves of light and the time over the blurred session, until something is
//! touched or the lock takes over from it.

mod app;
mod face;
mod pace;
mod playing;
mod run;
mod screen;
mod sea;
mod settings;
mod span;

pub use face::{Face, SHADOW};
pub use playing::{Playing, now as playing};
pub use run::{OPTIONS, run, start};
pub use sea::Sea;
pub use settings::Settings;
pub use span::{Placed, span};
