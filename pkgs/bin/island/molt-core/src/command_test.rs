use super::*;

#[test]
fn captures_output_and_stderr_lines() {
    let cancellation = AtomicBool::new(false);
    let mut lines = Vec::new();
    let output = run(
        Command::new("sh").args(["-c", "printf output; printf 'one\\ntwo\\n' >&2"]),
        "fixture",
        &cancellation,
        Duration::from_secs(2),
        OutputLimits {
            stdout: 1024,
            stderr: 1024,
        },
        |line| lines.push(line.to_owned()),
        |stderr| String::from_utf8_lossy(stderr).trim().to_owned(),
    )
    .unwrap();
    assert_eq!(output.stdout, b"output");
    assert_eq!(lines, ["one", "two"]);
}

#[test]
fn cancellation_terminates_descendants() {
    let cancellation = AtomicBool::new(true);
    let started = Instant::now();
    let error = run(
        Command::new("sh").args(["-c", "sleep 30 & wait"]),
        "fixture",
        &cancellation,
        Duration::from_secs(2),
        OutputLimits {
            stdout: 1024,
            stderr: 1024,
        },
        |_| {},
        |_| String::new(),
    )
    .unwrap_err();
    assert_eq!(error, CANCELLED);
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn bounds_stdout_and_keeps_the_stderr_tail() {
    let cancellation = AtomicBool::new(false);
    let error = run(
        Command::new("sh").args(["-c", "printf 12345; printf 'discard-this-tail' >&2; exit 1"]),
        "fixture",
        &cancellation,
        Duration::from_secs(2),
        OutputLimits {
            stdout: 4,
            stderr: 4,
        },
        |_| {},
        |stderr| String::from_utf8_lossy(stderr).to_string(),
    )
    .unwrap_err();
    assert!(error.ends_with("tail"));

    let error = run(
        Command::new("sh").args(["-c", "printf 12345"]),
        "fixture",
        &cancellation,
        Duration::from_secs(2),
        OutputLimits {
            stdout: 4,
            stderr: 4,
        },
        |_| {},
        |_| String::new(),
    )
    .unwrap_err();
    assert!(error.contains("stdout exceeded the 4-byte limit"));
}

#[test]
fn carriage_returns_write_over_their_line() {
    let stderr = b"Fetching from Git remotes: origin\ngit: ssh: Could not resolve hostname x: Name or service not known      \rgit: \nError: Git process failed\r\n\nPlease check\n";
    assert_eq!(
        terminal_text(stderr),
        "Fetching from Git remotes: origin\ngit: ssh: Could not resolve hostname x: Name or service not known\nError: Git process failed\n\nPlease check"
    );
    assert_eq!(terminal_text(b"50%\r100%\rok"), "ok0%");
}

#[test]
fn timeout_applies_after_the_leader_exits() {
    let cancellation = AtomicBool::new(false);
    let started = Instant::now();
    let error = run(
        Command::new("sh").args(["-c", "sleep 2 &"]),
        "fixture",
        &cancellation,
        Duration::from_millis(100),
        OutputLimits {
            stdout: 1024,
            stderr: 1024,
        },
        |_| {},
        |_| String::new(),
    )
    .unwrap_err();
    assert!(error.contains("timed out"));
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn leader_exit_observation_does_not_reap_and_detects_lost_ownership() {
    assert_eq!(classify_waitid(Ok(None)), Ok(LeaderState::Running));
    assert_eq!(classify_waitid(Err(Errno::CHILD)), Ok(LeaderState::Lost));
    assert!(!leader_is_owned(Ok(LeaderState::Lost)));
    assert!(!leader_is_owned(Err(Errno::INVAL)));
    assert!(leader_is_owned(Ok(LeaderState::Running)));
    assert!(leader_is_owned(Ok(LeaderState::Exited)));

    let mut child = Command::new("sh")
        .args(["-c", "exit 0"])
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(1);
    while observe_leader(&child).unwrap() != LeaderState::Exited {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    let pid = child_pid(&child).unwrap();
    assert!(!group_is_gone(pid));
    assert!(child.try_wait().unwrap().is_some());
    assert_eq!(observe_leader(&child), Ok(LeaderState::Lost));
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
        let pid = child.id();
        let started = Instant::now();
        reap_after_abort(child, outcome);
        assert!(started.elapsed() < Duration::from_millis(150));

        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match std::fs::read_to_string(format!("/proc/{pid}/status")) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
                _ => {
                    assert!(Instant::now() < deadline, "reaper did not reap child {pid}");
                    thread::sleep(Duration::from_millis(10));
                }
            }
        }
    }
}

#[test]
fn sigterm_returns_promptly_when_only_zombie_leader_remains() {
    let mut child = Command::new("sh")
        .args(["-c", "exec sleep 30"])
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child_pid(&child).unwrap();
    let started = Instant::now();
    assert_eq!(signal_for_termination(&mut child), KillOutcome::Signaled);
    assert!(started.elapsed() < Duration::from_millis(300));
    assert_eq!(observe_leader(&child), Ok(LeaderState::Exited));
    assert!(!group_is_gone(pid));
    let _ = child.wait();
}

#[test]
fn live_descendant_keeps_group_active_after_leader_exits() {
    let mut child = Command::new("sh")
        .args(["-c", "sleep 30 &"])
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child_pid(&child).unwrap();
    let deadline = Instant::now() + Duration::from_secs(1);
    while observe_leader(&child).unwrap() != LeaderState::Exited {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!only_zombie_leader_remains(&child, pid));
    assert_eq!(signal_for_termination(&mut child), KillOutcome::Signaled);
    let wait_gone = Instant::now() + Duration::from_secs(1);
    while !only_zombie_leader_remains(&child, pid) {
        assert!(Instant::now() < wait_gone);
        thread::sleep(Duration::from_millis(5));
    }
    let _ = child.wait();
}

#[test]
fn term_resistant_descendant_is_killed_after_leader_exits() {
    let mut child = Command::new("sh")
        .args(["-c", "sh -c 'trap \"\" TERM; echo $$; exec sleep 30' &"])
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut line = [0u8; 32];
    let mut read = 0;
    while read < line.len() {
        let n = stdout.read(&mut line[read..]).unwrap();
        if n == 0 {
            break;
        }
        read += n;
        if line[..read].contains(&b'\n') {
            break;
        }
    }
    let descendant_pid: i32 = std::str::from_utf8(&line[..read])
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let descendant = Pid::from_raw(descendant_pid).unwrap();
    let pgid = child_pid(&child).unwrap();

    let deadline = Instant::now() + Duration::from_secs(1);
    while observe_leader(&child).unwrap() != LeaderState::Exited {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(getpgid(Some(descendant)), Ok(pgid));
    assert!(!only_zombie_leader_remains(&child, pgid));

    assert_eq!(signal_for_termination(&mut child), KillOutcome::Signaled);

    let wait_dead = Instant::now() + Duration::from_secs(1);
    while getpgid(Some(descendant)) == Ok(pgid) {
        assert!(Instant::now() < wait_dead);
        thread::sleep(Duration::from_millis(10));
    }
    let _ = child.wait();
}
