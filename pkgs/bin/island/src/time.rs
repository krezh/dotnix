use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

/// What `clock` tells, as `clock_gettime` names it.
pub fn read_clock(clock: libc::clockid_t) -> Option<Duration> {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // `now` lives past the call, and the clock is only read.
    if unsafe { libc::clock_gettime(clock, &raw mut now) } != 0 {
        return None;
    }
    Some(Duration::new(
        u64::try_from(now.tv_sec).ok()?,
        u32::try_from(now.tv_nsec).ok()?,
    ))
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
