//! What the idle feature tells `island ctl`: the steps it takes, and what keeps the screen awake.

use std::time::Duration;

use super::step::Step;

/// Who asked for the screen to stay awake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// An app, through `org.freedesktop.ScreenSaver`.
    App,
    /// Through logind, as `systemd-inhibit --what=idle` does.
    System,
    /// island itself, as caffeine does.
    Island,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Awake {
    pub who: String,
    pub why: String,
    pub by: By,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// Whether island minds the session going idle; not in a preview, nor when turned off.
    pub minding: bool,
    pub steps: Vec<(Step, Duration)>,
    /// How long after the idle lock a touch still unlocks.
    pub grace: Duration,
    pub awake: Vec<Awake>,
    /// Another program answers apps asking the screen to stay awake.
    pub unheard: Option<String>,
}
