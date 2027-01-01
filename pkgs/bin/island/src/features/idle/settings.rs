//! `[features.idle]` in the config.

use std::time::Duration;

use serde::Deserialize;

use super::step::Step;
use crate::limits::at_least;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// Whether island minds the session going idle at all.
    pub enable: bool,
    /// Seconds without a key or movement before each step; 0 leaves it out.
    pub screensaver: u32,
    pub lock: u32,
    pub screens_off: u32,
    pub suspend: u32,
    /// Seconds after the idle lock in which any key or movement still takes it back.
    #[serde(deserialize_with = "at_least::<0, _, _>")]
    pub grace: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enable: true,
            screensaver: 600,
            lock: 900,
            screens_off: 1200,
            suspend: 1800,
            grace: 3.0,
        }
    }
}

impl Settings {
    /// The steps taken, each with how long nothing is touched before it, soonest first.
    pub fn steps(&self) -> Vec<(Step, Duration)> {
        let mut steps: Vec<(Step, Duration)> = Step::ALL
            .into_iter()
            .map(|step| {
                let seconds = match step {
                    Step::Screensaver => self.screensaver,
                    Step::Lock => self.lock,
                    Step::ScreensOff => self.screens_off,
                    Step::Suspend => self.suspend,
                };
                (step, Duration::from_secs(seconds.into()))
            })
            .filter(|(_, after)| !after.is_zero())
            .collect();
        steps.sort_by_key(|(_, after)| *after);
        steps
    }

    pub fn grace(&self) -> Duration {
        Duration::try_from_secs_f32(self.grace).unwrap_or(Duration::ZERO)
    }
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
