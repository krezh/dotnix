//! `[screensaver]` in the config.

use std::time::Duration;

use serde::Deserialize;

use crate::limits::{at_least, within};

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// The most frames a second, or the nearest that divides a screen's own; every refresh without.
    #[serde(deserialize_with = "within::<15, 240, _, _>")]
    pub fps: Option<u32>,
    /// How fast the waves go, 1 being as they were made.
    #[serde(deserialize_with = "within::<0, 10, _, _>")]
    pub speed: f32,
    /// How dark the session behind them is.
    #[serde(deserialize_with = "within::<0, 1, _, _>")]
    pub opacity: f32,
    /// Whether the compositor blurs the session behind them.
    pub blur: bool,
    /// Whether the time and the date show.
    pub clock: bool,
    /// Whether those wander slowly, so nothing stands still for hours.
    pub clock_drift: bool,
    /// Whether the waves are one scene across every screen.
    pub span_outputs: bool,
    /// How far the pointer moves before that ends it, in pixels.
    #[serde(deserialize_with = "at_least::<0, _, _>")]
    pub motion_threshold: f32,
    /// Seconds it takes to come in.
    #[serde(deserialize_with = "at_least::<0, _, _>")]
    pub fade: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            fps: None,
            speed: 1.0,
            opacity: 0.0,
            blur: true,
            clock: true,
            clock_drift: true,
            span_outputs: true,
            motion_threshold: 5.0,
            fade: 0.6,
        }
    }
}

impl Settings {
    /// How long the waves have gone on so long after it started.
    pub fn gone(&self, elapsed: Duration) -> Duration {
        elapsed.mul_f64(self.speed.max(0.0).into())
    }

    /// How much of it there is so long after it started.
    pub fn come(&self, elapsed: Duration) -> f32 {
        if self.fade <= 0.0 {
            return 1.0;
        }
        crate::math::smoothstep(elapsed.as_secs_f32() / self.fade)
    }
}
