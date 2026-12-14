//! When a screen's next frame is due, so it is drawn no more often than is asked for and every
//! frame shows equally long.

use std::time::{Duration, Instant};

/// A whole number of a screen's refreshes, the one nearest `fps` frames a second, or no time at all
/// if nothing limits them; `rate` is in thousandths of a hertz.
pub fn interval(fps: Option<u32>, rate: i32) -> Duration {
    let Some(fps) = fps else {
        return Duration::ZERO;
    };
    let fps = f64::from(fps.max(1));
    if rate <= 0 {
        return Duration::from_secs_f64(1.0 / fps);
    }
    let refresh = f64::from(rate) / 1000.0;
    Duration::from_secs_f64((refresh / fps).round().max(1.0) / refresh)
}

pub struct Pace {
    pub interval: Duration,
    next: Instant,
}

impl Pace {
    pub fn new(interval: Duration, now: Instant) -> Self {
        Self {
            interval,
            next: now,
        }
    }

    /// A little early is in time, as the compositor asks for a frame up to a refresh ahead.
    pub fn due(&self) -> Instant {
        self.next
            .checked_sub(self.interval / 8)
            .unwrap_or(self.next)
    }

    /// A frame was drawn. A little late, the next is not put off for it.
    pub fn drawn(&mut self, now: Instant) {
        let next = self.next + self.interval;
        self.next = if next >= now {
            next
        } else {
            now + self.interval
        };
    }
}

#[cfg(test)]
#[path = "pace_test.rs"]
mod tests;
