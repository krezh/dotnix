//! Ends this process if it hangs, such as on a graphics card that stopped answering, so the one
//! minding it can start another. The kernel counts, so nothing here has to keep working for it.

use std::{ptr, time::Duration};

/// Getting the screen locked takes no longer than this. A machine going to sleep waits five
/// seconds, which has to do for a second try too.
pub const STARTS_WITHIN: Duration = Duration::from_secs(3);
/// Nor does anything after that.
pub const ANSWERS_WITHIN: Duration = Duration::from_secs(5);

/// Ends the process unless this is called again, or [`rest`], before `within` is over. Time asleep
/// does not count.
pub fn expect(within: Duration) {
    let timer = libc::itimerval {
        it_interval: libc::timeval {
            tv_sec: 0,
            tv_usec: 0,
        },
        it_value: libc::timeval {
            tv_sec: within.as_secs() as libc::time_t,
            tv_usec: within.subsec_micros().into(),
        },
    };
    // Its signal ends a process that does not handle it, which is asked for.
    unsafe {
        libc::signal(libc::SIGALRM, libc::SIG_DFL);
        libc::setitimer(libc::ITIMER_REAL, &raw const timer, ptr::null_mut());
    }
}

/// There is nothing to do for now, for however long.
pub fn rest() {
    expect(Duration::ZERO);
}
