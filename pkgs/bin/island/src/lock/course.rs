//! What the process minding the lock does once the one that locks is gone.

use std::time::Duration;

/// How the one that locks ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// The session is open again.
    Unlocked,
    /// The compositor or PAM would not have it, which another try does not change.
    Refused,
    Broke,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Stop,
    GiveUp,
    /// Starts another; a plain one needs neither the graphics card nor the bar.
    Again {
        plain: bool,
    },
}

/// One that held this long was working.
const HELD: Duration = Duration::from_secs(10);
/// Failures in a row, each a second apart, after which the screen is left as it is.
const MOST_UNLOCKED: u32 = 5;
const MOST_REFUSED: u32 = 10;

/// What has happened so far.
#[derive(Default)]
pub struct Course {
    /// The compositor has locked the screen, and keeps it so.
    pub locked: bool,
    plain: bool,
    failed: u32,
}

impl Course {
    /// One ended as `end` after `ran`, having locked the screen or not.
    pub fn after(&mut self, end: End, had_locked: bool, ran: Duration) -> Next {
        if end == End::Unlocked {
            return Next::Stop;
        }
        self.locked |= had_locked;
        let held = had_locked && ran >= HELD;
        self.failed = if had_locked { 0 } else { self.failed + 1 };
        let most = match (self.locked, end) {
            (false, End::Refused) => 0,
            (false, _) => MOST_UNLOCKED,
            (true, End::Refused) => MOST_REFUSED,
            (true, _) => u32::MAX,
        };
        if self.failed > most {
            return Next::GiveUp;
        }
        self.plain |= !held;
        Next::Again { plain: self.plain }
    }
}

#[cfg(test)]
#[path = "course_test.rs"]
mod tests;
