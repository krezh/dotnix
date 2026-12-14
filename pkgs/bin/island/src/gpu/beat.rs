//! When the frame being drawn will be shown, from when the compositor last showed one, so what
//! moves is placed for the moment it is seen rather than the moment it was drawn.

use std::time::Duration;

use crate::time::read_clock;

/// A frame shown longer ago than this says nothing of when the next will be.
const STALE: Duration = Duration::from_secs(1);

/// A frame the compositor showed: when, on its clock, and how long until its next refresh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub at: Duration,
    pub refresh: Duration,
}

#[derive(Default)]
pub struct Beat {
    /// The compositor's clock, as `clock_gettime` names it.
    pub clock: Option<u32>,
    pub shown: Option<Shown>,
}

impl Beat {
    /// How long from now until the frame drawn now is shown; nothing if that cannot be told.
    pub fn ahead(&self) -> Duration {
        let (Some(clock), Some(shown)) = (self.clock, self.shown) else {
            return Duration::ZERO;
        };
        read_clock(clock as libc::clockid_t).map_or(Duration::ZERO, |now| ahead_of(shown, now))
    }
}

/// How long from `now` until the first refresh after it, counting from `shown`.
pub fn ahead_of(shown: Shown, now: Duration) -> Duration {
    if shown.refresh.is_zero() {
        return Duration::ZERO;
    }
    let Some(since) = now.checked_sub(shown.at) else {
        return Duration::ZERO;
    };
    if since > STALE {
        return Duration::ZERO;
    }
    let frames = since.as_nanos().div_ceil(shown.refresh.as_nanos()).max(1);
    let next = shown.at + Duration::from_nanos((shown.refresh.as_nanos() * frames) as u64);
    next - now
}

#[cfg(test)]
#[path = "beat_test.rs"]
mod tests;
