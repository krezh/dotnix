//! What to do as the session goes idle and comes back, and as apps ask for it to stay awake,
//! without doing any of it.

use std::time::Duration;

use super::{settings::Settings, state::Awake, step::Step};

/// What happened.
#[derive(Debug, PartialEq)]
pub enum Heard {
    /// Nothing was touched for as long as the step waits.
    Idled(Step),
    /// Something was touched after a step's wait was over.
    Resumed(Step),
    /// Something was touched while the screens were off.
    Touched,
    /// Every app asking for the screen to stay awake.
    Apps(Vec<Awake>),
    /// Everything holding logind back from going idle.
    System(Vec<Awake>),
    /// What in island itself keeps the screen awake, as caffeine does.
    Island(Vec<Awake>),
    /// logind asks for the session to be locked, as `loginctl lock-session` does.
    LockAsked,
    /// The machine woke from sleep, which may be without anyone touching it.
    Woke,
    SuspendRefused,
    Answering,
    Settings(Settings),
}

/// What to do about it.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// Wait for each step afresh, from now.
    Arm(Vec<(Step, Duration)>),
    /// Wait for none.
    Disarm,
    Take(Step),
    /// Lock without any grace.
    Lock,
    ScreensOn,
    /// Hear the next touch, whatever keeps the screen awake.
    WatchTouch,
}

pub struct Plan {
    /// Whether going idle is minded at all; what keeps it awake is known either way.
    minding: bool,
    steps: Vec<(Step, Duration)>,
    apps: Vec<Awake>,
    system: Vec<Awake>,
    island: Vec<Awake>,
    screens_off: bool,
}

impl Plan {
    pub fn new(steps: Vec<(Step, Duration)>) -> Self {
        Self {
            minding: true,
            steps,
            apps: Vec::new(),
            system: Vec::new(),
            island: Vec::new(),
            screens_off: false,
        }
    }

    pub fn start(&self) -> Vec<Do> {
        if self.waits() {
            vec![Do::Arm(self.steps.clone())]
        } else {
            Vec::new()
        }
    }

    fn waits(&self) -> bool {
        self.minding && !self.kept_awake()
    }

    pub fn kept_awake(&self) -> bool {
        !self.apps.is_empty() || !self.system.is_empty() || !self.island.is_empty()
    }

    pub fn awake(&self) -> Vec<Awake> {
        self.island
            .iter()
            .chain(&self.apps)
            .chain(&self.system)
            .cloned()
            .collect()
    }

    pub fn hear(&mut self, heard: Heard) -> Vec<Do> {
        match heard {
            Heard::Idled(_) if !self.waits() => Vec::new(),
            Heard::Idled(Step::ScreensOff) => {
                self.screens_off = true;
                vec![Do::Take(Step::ScreensOff), Do::WatchTouch]
            }
            Heard::Idled(step) => vec![Do::Take(step)],
            Heard::Resumed(_) | Heard::Touched => self.screens_on(),
            Heard::Apps(apps) => {
                let was = self.waits();
                self.apps = apps;
                self.rearm(was)
            }
            Heard::System(system) => {
                let was = self.waits();
                self.system = system;
                self.rearm(was)
            }
            Heard::Island(island) => {
                let was = self.waits();
                self.island = island;
                self.rearm(was)
            }
            Heard::Settings(settings) => {
                let was = self.waits();
                self.minding = settings.enable;
                let steps = settings.steps();
                if was && self.minding && steps != self.steps {
                    self.steps = steps;
                    return self.start();
                }
                self.steps = steps;
                self.rearm(was)
            }
            Heard::LockAsked if self.minding => vec![Do::Lock],
            Heard::LockAsked | Heard::Answering => Vec::new(),
            Heard::Woke if !self.minding => self.screens_on(),
            Heard::Woke => {
                self.screens_off = false;
                let mut done = vec![Do::ScreensOn];
                done.extend(self.start());
                done
            }
            Heard::SuspendRefused => self.start(),
        }
    }

    fn screens_on(&mut self) -> Vec<Do> {
        if std::mem::take(&mut self.screens_off) {
            vec![Do::ScreensOn]
        } else {
            Vec::new()
        }
    }

    /// Waits afresh once nothing keeps the screen awake any more, so a video that just ended does
    /// not leave the screen to go dark at once; and waits for nothing while something does.
    fn rearm(&self, was: bool) -> Vec<Do> {
        match (was, self.waits()) {
            (false, true) => vec![Do::Arm(self.steps.clone())],
            (true, false) => vec![Do::Disarm],
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
#[path = "plan_test.rs"]
mod tests;
