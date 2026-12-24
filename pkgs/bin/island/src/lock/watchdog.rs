//! Ends this process if it hangs, such as on a graphics card that stopped answering, so the one
//! minding it can start another. The kernel counts, so nothing here has to keep working for it.

use std::{
    io,
    mem::MaybeUninit,
    ptr,
    time::{Duration, Instant},
};

use rustix::process::Signal;

use crate::signals;

/// Getting the screen locked takes no longer than this. A machine going to sleep waits five
/// seconds, which has to do for a second try too.
pub const STARTS_WITHIN: Duration = Duration::from_secs(3);
/// Nor does anything after that.
pub const ANSWERS_WITHIN: Duration = Duration::from_secs(5);

const MIN_ARM: Duration = Duration::from_micros(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Arm(Duration),
    Disarm,
}

#[derive(Clone, Copy, Debug)]
pub struct Watchdog {
    startup_deadline: Option<Instant>,
}

impl Watchdog {
    pub fn start(now: Instant) -> Result<Self, String> {
        Self::start_with(now, run_action)
    }

    fn start_with(
        now: Instant,
        run: impl FnOnce(Action) -> io::Result<()>,
    ) -> Result<Self, String> {
        let watchdog = Self::from_start(now);
        watchdog.arm_with(now, run)?;
        Ok(watchdog)
    }

    fn from_start(now: Instant) -> Self {
        Self {
            startup_deadline: Some(now + STARTS_WITHIN),
        }
    }

    pub fn confirmed(&self) -> bool {
        self.startup_deadline.is_none()
    }

    pub fn active_action(&self, now: Instant) -> Action {
        match self.startup_deadline {
            Some(deadline) => Action::Arm(deadline.saturating_duration_since(now).max(MIN_ARM)),
            None => Action::Arm(ANSWERS_WITHIN),
        }
    }

    pub fn poll_action(&self, idle: bool, now: Instant) -> Action {
        if idle && self.confirmed() {
            Action::Disarm
        } else {
            self.active_action(now)
        }
    }

    pub fn arm(&self, now: Instant) -> Result<(), String> {
        self.arm_with(now, run_action)
    }

    fn arm_with(
        &self,
        now: Instant,
        run: impl FnOnce(Action) -> io::Result<()>,
    ) -> Result<(), String> {
        apply_with(self.active_action(now), run)
    }

    /// Stops counting, for what takes as long as it takes.
    pub fn rest(&self) -> Result<(), String> {
        apply_with(Action::Disarm, run_action)
    }

    pub fn confirm(&mut self) -> Result<(), String> {
        self.confirm_with(run_action)
    }

    fn confirm_with(&mut self, run: impl FnOnce(Action) -> io::Result<()>) -> Result<(), String> {
        if self.startup_deadline.is_some() {
            apply_with(Action::Arm(ANSWERS_WITHIN), run)?;
            self.startup_deadline = None;
        }
        Ok(())
    }

    pub fn before_poll(&self, idle: bool, now: Instant) -> Result<(), String> {
        self.before_poll_with(idle, now, run_action)
    }

    fn before_poll_with(
        &self,
        idle: bool,
        now: Instant,
        run: impl FnOnce(Action) -> io::Result<()>,
    ) -> Result<(), String> {
        apply_with(self.poll_action(idle, now), run)
    }

    pub fn after_poll(&self, now: Instant) -> Result<(), String> {
        self.arm(now)
    }
}

fn timeval(within: Duration) -> libc::timeval {
    if within.is_zero() {
        return libc::timeval {
            tv_sec: 0,
            tv_usec: 0,
        };
    }
    let mut secs = within.as_secs();
    let mut usecs = within.subsec_nanos().div_ceil(1_000);
    if usecs >= 1_000_000 {
        secs = secs.saturating_add(1);
        usecs = 0;
    }
    let (tv_sec, tv_usec) = match libc::time_t::try_from(secs) {
        Ok(tv_sec) => (tv_sec, libc::suseconds_t::from(usecs)),
        Err(_) => (libc::time_t::MAX, 999_999),
    };
    libc::timeval { tv_sec, tv_usec }
}

fn prepare_sigalrm() -> io::Result<()> {
    signals::restore_default(Signal::ALARM)?;
    let mut set = MaybeUninit::<libc::sigset_t>::zeroed();
    // Unblock only SIGALRM, after restoring its default action. Each call uses the
    // local set, initialized by sigemptyset before either subsequent call.
    #[expect(unsafe_code)]
    let rc = unsafe {
        if libc::sigemptyset(set.as_mut_ptr()) != 0
            || libc::sigaddset(set.as_mut_ptr(), libc::SIGALRM) != 0
        {
            return Err(io::Error::last_os_error());
        }
        libc::pthread_sigmask(libc::SIG_UNBLOCK, set.as_ptr(), ptr::null_mut())
    };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc));
    }
    Ok(())
}

fn set_timer(it_value: libc::timeval) -> io::Result<()> {
    let timer = libc::itimerval {
        it_interval: libc::timeval {
            tv_sec: 0,
            tv_usec: 0,
        },
        it_value,
    };
    // The kernel copies this one-shot timer and needs no previous-value buffer.
    #[expect(unsafe_code)]
    let result = unsafe { libc::setitimer(libc::ITIMER_REAL, &raw const timer, ptr::null_mut()) };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn run_action(action: Action) -> io::Result<()> {
    match action {
        Action::Arm(within) => {
            prepare_sigalrm()?;
            set_timer(timeval(within))
        }
        Action::Disarm => set_timer(libc::timeval {
            tv_sec: 0,
            tv_usec: 0,
        }),
    }
}

fn apply_with(action: Action, run: impl FnOnce(Action) -> io::Result<()>) -> Result<(), String> {
    run(action).map_err(|error| format!("cannot update lock watchdog: {error}"))
}

#[cfg(test)]
#[path = "watchdog_test.rs"]
mod tests;
