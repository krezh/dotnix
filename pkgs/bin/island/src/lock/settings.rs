//! `[lock]` in the config.

use serde::Deserialize;

use super::transition::Transition;
use crate::config::number;

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// How softly the glass blurs the wallpaper, in pixels on a screen 900 tall.
    #[serde(deserialize_with = "number")]
    pub blur: f32,
    /// How dark the glass is, from 0 to 1.
    #[serde(deserialize_with = "number")]
    pub tint: f32,
    /// Seconds in which any key or movement still takes the lock back.
    #[serde(deserialize_with = "number")]
    pub grace: f32,
    /// Whether what is behind the glass flows, as the waves do, rather than lying still.
    pub flow: bool,
    /// Whether the screen is locked before the machine sleeps.
    pub before_sleep: bool,
    /// How awww changes the wallpaper, so it changes behind the glass the same way.
    pub transition: Transition,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            blur: 36.0,
            tint: 0.4,
            grace: 0.0,
            flow: true,
            before_sleep: true,
            transition: Transition::default(),
        }
    }
}
