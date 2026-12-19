#![forbid(unsafe_code)]

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rustix::{
    event::{PollFd, poll},
    io::{self, Errno},
    time::{ClockId, DynamicClockId, Timespec, clock_gettime_dynamic},
};

/// Round up to a whole millisecond without overflowing a signed poll timeout.
pub fn poll_timeout(left: Duration) -> Timespec {
    let millis = left.as_nanos().div_ceil(1_000_000).min(i32::MAX as u128);
    Timespec::try_from(Duration::from_millis(millis as u64)).unwrap()
}

/// Poll once even at the deadline, so a zero timeout still checks readiness.
pub fn poll_until(fds: &mut [PollFd<'_>], deadline: Instant) -> io::Result<usize> {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match poll(fds, Some(&poll_timeout(left))) {
            Err(Errno::INTR) => continue,
            Ok(0) if Instant::now() < deadline => continue,
            result => return result,
        }
    }
}

/// The inverse of `seconds()`; anything before the epoch is the epoch.
pub fn at(seconds: i64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(u64::try_from(seconds).unwrap_or(0))
}

pub fn seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |elapsed| {
        i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
    })
}

pub fn millis(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |elapsed| {
        i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
    })
}

/// A named Linux clock. A compositor's descriptor-backed clock ID is not ours to borrow.
pub fn read_clock(clock: libc::clockid_t) -> Option<Duration> {
    let id = match clock {
        libc::CLOCK_TAI => DynamicClockId::Tai,
        _ => DynamicClockId::Known(ClockId::try_from(clock).ok()?),
    };
    clock_gettime_dynamic(id).ok()?.try_into().ok()
}

/// `at`, gone by or yet to come, since the machine started: the same in every process.
pub fn monotonic_at(at: Instant) -> Duration {
    let now = Instant::now();
    let since = now.saturating_duration_since(at);
    let ahead = at.saturating_duration_since(now);
    (read_clock(libc::CLOCK_MONOTONIC).unwrap_or_default() + ahead).saturating_sub(since)
}

/// The moment [`monotonic_at`] tells as `told`, if that is gone by.
pub fn instant_at(told: Duration) -> Option<Instant> {
    let now = Instant::now();
    now.checked_sub(monotonic_at(now).checked_sub(told)?)
}

pub fn now() -> i64 {
    seconds(SystemTime::now())
}

pub fn now_ms() -> i64 {
    millis(SystemTime::now())
}
