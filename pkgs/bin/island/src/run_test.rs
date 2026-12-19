#![forbid(unsafe_code)]

use std::{
    fs,
    io::ErrorKind,
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use rustix::process::Pid;

use super::{
    KillOutcome, child_still_owned, output, reap_after_abort, should_fallback_after_pidfd_signal,
    wait_exit_nowait,
};

fn process_is_dead(pid: i32) -> bool {
    match fs::read_to_string(format!("/proc/{pid}/status")) {
        Err(error) if error.kind() == ErrorKind::NotFound => true,
        Ok(status) => status
            .lines()
            .find_map(|line| line.strip_prefix("State:"))
            .is_some_and(|state| {
                matches!(
                    state.trim_start().as_bytes().first().copied(),
                    Some(b'Z' | b'X' | b'x')
                )
            }),
        Err(_) => false,
    }
}

fn process_is_gone(pid: i32) -> bool {
    matches!(
        fs::read_to_string(format!("/proc/{pid}/status")),
        Err(error) if error.kind() == ErrorKind::NotFound
    )
}

#[test]
fn inherited_sigchld_ignore_does_not_discard_exit_status() {
    const CHILD: &str = "ISLAND_TEST_INHERITED_SIGCHLD";
    if std::env::var_os(CHILD).is_some() {
        crate::signals::restore_default(rustix::process::Signal::CHILD).unwrap();
        let status = Command::new("sh").args(["-c", "exit 37"]).status().unwrap();
        std::process::exit(status.code().unwrap());
    }

    let output = Command::new("env")
        .arg("--ignore-signal=CHLD")
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "run::tests::inherited_sigchld_ignore_does_not_discard_exit_status",
        ])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(37), "{output:?}");
}

#[test]
fn captures_stdout_stderr_and_exit_code() {
    let result = output(
        "sh",
        &["-c", "printf hello; printf '  warn  \\n' >&2; exit 7"],
        Duration::from_secs(2),
    )
    .unwrap();
    assert!(!result.success);
    assert_eq!(result.code, Some(7));
    assert_eq!(result.stdout, "hello");
    assert_eq!(result.stderr, "warn");
}

#[test]
fn timeout_kills_descendant_after_leader_exits() {
    let pid_file = std::env::temp_dir().join(format!(
        "island-run-test-descendant-{}-{:?}",
        std::process::id(),
        thread::current().id()
    ));
    let _ = fs::remove_file(&pid_file);
    let script = format!(
        "sleep 30 & printf '%s\\n' \"$!\" > '{}'",
        pid_file.display()
    );
    let started = Instant::now();
    let error = match output("sh", &["-c", &script], Duration::from_millis(300)) {
        Ok(_) => panic!("expected timeout"),
        Err(error) => error,
    };
    assert!(error.contains("timed out"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(1));

    let contents = fs::read_to_string(&pid_file).expect("descendant pid file must be written");
    let _ = fs::remove_file(&pid_file);
    let desc_pid: i32 = contents.trim().parse().expect("valid descendant pid");

    let deadline = Instant::now() + Duration::from_millis(500);
    let mut dead = false;
    while Instant::now() < deadline {
        if process_is_dead(desc_pid) {
            dead = true;
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(dead, "descendant process {desc_pid} survived timeout");
}

#[test]
fn timeout_kills_child_that_closed_stdio_early() {
    let started = Instant::now();
    let error = match output(
        "sh",
        &["-c", "exec >/dev/null 2>&1; sleep 30"],
        Duration::from_millis(100),
    ) {
        Ok(_) => panic!("expected timeout"),
        Err(error) => error,
    };
    assert!(error.contains("timed out"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn lost_ownership_never_falls_back_to_numeric_group_kill() {
    assert!(!should_fallback_after_pidfd_signal(libc::ESRCH));
    assert!(!should_fallback_after_pidfd_signal(libc::EPERM));
    assert!(should_fallback_after_pidfd_signal(libc::EINVAL));
    assert!(should_fallback_after_pidfd_signal(libc::ENOSYS));
    assert!(should_fallback_after_pidfd_signal(libc::EOPNOTSUPP));

    let mut child = Command::new("sh")
        .args(["-c", "exit 0"])
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = Pid::from_child(&child);
    assert!(wait_exit_nowait(pid, None, Instant::now() + Duration::from_secs(2)).unwrap());
    assert!(child_still_owned(pid));
    assert!(child.wait().unwrap().success());
    assert!(!child_still_owned(pid));
}

#[test]
fn failed_signal_cleanup_returns_promptly_and_reaps_later() {
    for outcome in [KillOutcome::Failed, KillOutcome::Lost] {
        let child = Command::new("sh")
            .args(["-c", "sleep 0.25"])
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let pid = i32::try_from(child.id()).unwrap();
        let started = Instant::now();
        reap_after_abort(child, outcome);
        assert!(started.elapsed() < Duration::from_millis(150));

        let deadline = Instant::now() + Duration::from_secs(2);
        while !process_is_gone(pid) {
            assert!(Instant::now() < deadline, "reaper did not reap child {pid}");
            thread::sleep(Duration::from_millis(10));
        }
    }
}
