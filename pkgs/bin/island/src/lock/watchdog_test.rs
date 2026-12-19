#![forbid(unsafe_code)]

use std::{
    io,
    os::unix::process::ExitStatusExt,
    process::Command,
    time::{Duration, Instant},
};

use super::{ANSWERS_WITHIN, Action, MIN_ARM, STARTS_WITHIN, Watchdog, run_action, timeval};

#[test]
fn watchdog_overrides_inherited_alarm_mask_and_ignore() {
    const CHILD: &str = "ISLAND_TEST_INHERITED_ALARM";
    if std::env::var_os(CHILD).is_some() {
        run_action(Action::Arm(Duration::from_millis(10))).unwrap();
        std::thread::sleep(Duration::from_secs(1));
        panic!("watchdog did not terminate the child");
    }

    let output = Command::new("env")
        .args(["--ignore-signal=ALRM", "--block-signal=ALRM"])
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "lock::watchdog::tests::watchdog_overrides_inherited_alarm_mask_and_ignore",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert_eq!(output.status.signal(), Some(libc::SIGALRM), "{output:?}");
}

#[test]
fn timeval_preserves_zero_and_rounds_sub_microsecond_up() {
    let zero = timeval(Duration::ZERO);
    assert_eq!((zero.tv_sec, zero.tv_usec), (0, 0));

    for nanos in [1, 500, 999, 1_000] {
        let tv = timeval(Duration::from_nanos(nanos));
        assert_eq!((tv.tv_sec, tv.tv_usec), (0, 1));
    }

    let tv = timeval(Duration::from_nanos(1_001));
    assert_eq!((tv.tv_sec, tv.tv_usec), (0, 2));

    let carry = timeval(Duration::from_nanos(999_999_001));
    assert_eq!((carry.tv_sec, carry.tv_usec), (1, 0));

    let exact = timeval(Duration::from_secs(3));
    assert_eq!((exact.tv_sec, exact.tv_usec), (3, 0));

    let max = timeval(Duration::MAX);
    assert_eq!(max.tv_sec, libc::time_t::MAX);
    assert_eq!(max.tv_usec, 999_999);
}

#[test]
fn watchdog_keeps_startup_deadline_armed_until_confirmed() {
    let start = Instant::now();
    let mut watchdog = Watchdog::from_start(start);
    assert!(!watchdog.confirmed());
    assert_eq!(watchdog.active_action(start), Action::Arm(STARTS_WITHIN));

    let mid = start + Duration::from_secs(1);
    let expected = STARTS_WITHIN - Duration::from_secs(1);
    assert_eq!(watchdog.active_action(mid), Action::Arm(expected));
    assert_eq!(watchdog.poll_action(true, mid), Action::Arm(expected));
    assert_eq!(watchdog.poll_action(false, mid), Action::Arm(expected));

    let past = start + STARTS_WITHIN + Duration::from_secs(2);
    assert_eq!(watchdog.active_action(past), Action::Arm(MIN_ARM));
    assert_eq!(watchdog.poll_action(true, past), Action::Arm(MIN_ARM));

    watchdog.confirm_with(|_| Ok(())).expect("confirm");
    assert!(watchdog.confirmed());
    assert_eq!(watchdog.active_action(past), Action::Arm(ANSWERS_WITHIN));
    assert_eq!(watchdog.poll_action(true, past), Action::Disarm);
    assert_eq!(
        watchdog.poll_action(false, past),
        Action::Arm(ANSWERS_WITHIN)
    );
}

#[test]
fn watchdog_surfaces_arm_and_poll_failures() {
    let start = Instant::now();
    let fail = |_| Err(io::Error::from_raw_os_error(libc::EINVAL));

    assert!(Watchdog::start_with(start, fail).is_err());

    let mut watchdog = Watchdog::from_start(start);
    assert!(watchdog.arm_with(start, fail).is_err());
    assert!(watchdog.before_poll_with(true, start, fail).is_err());
    assert!(watchdog.confirm_with(fail).is_err());
    assert!(!watchdog.confirmed());

    watchdog.confirm_with(|_| Ok(())).expect("confirm");
    assert!(watchdog.before_poll_with(true, start, fail).is_err());
    assert!(watchdog.arm_with(start, fail).is_err());
}
