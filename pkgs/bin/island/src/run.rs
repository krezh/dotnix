use std::{
    io::{self, Read},
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::process::CommandExt,
    },
    process::{Child, Command, Stdio},
    ptr,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags},
    io::{Errno, retry_on_intr},
    process::{
        Pid, PidfdFlags, Signal, WaitId, WaitIdOptions, kill_process_group, pidfd_open, waitid,
    },
};

const REAP_GRACE: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KillOutcome {
    Signaled,
    Lost,
    Failed,
}

pub struct Output {
    pub success: bool,
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    /// What the program said on stderr, or else `otherwise`.
    pub fn failure(&self, otherwise: impl Into<String>) -> String {
        if self.stderr.is_empty() {
            otherwise.into()
        } else {
            self.stderr.clone()
        }
    }
}

fn should_fallback_after_pidfd_signal(errno: i32) -> bool {
    matches!(errno, libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP)
}

fn poll_exit(pid: Pid) -> rustix::io::Result<bool> {
    // Keep the leader waitable so its PID cannot be reused before group cleanup.
    waitid(
        WaitId::Pid(pid),
        WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT,
    )
    .map(|status| status.is_some())
}

fn child_still_owned(pid: Pid) -> bool {
    retry_on_intr(|| poll_exit(pid)).is_ok()
}

pub fn kill_group(pid: Pid, handle: Option<&OwnedFd>) -> KillOutcome {
    if let Some(handle) = handle {
        // rustix's pidfd_send_signal fixes flags to zero, targeting only the leader.
        // SAFETY: The pidfd stays open for the call and a null siginfo is allowed.
        #[expect(unsafe_code)]
        let signalled = unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                handle.as_raw_fd() as libc::c_long,
                libc::SIGKILL as libc::c_long,
                ptr::null::<libc::siginfo_t>(),
                libc::PIDFD_SIGNAL_PROCESS_GROUP as libc::c_long,
            )
        };
        if signalled == 0 {
            return KillOutcome::Signaled;
        }
        let errno = io::Error::last_os_error().raw_os_error().unwrap_or(0);
        if errno == libc::ESRCH {
            return KillOutcome::Lost;
        }
        if !should_fallback_after_pidfd_signal(errno) {
            return KillOutcome::Failed;
        }
    }
    if !child_still_owned(pid) {
        return KillOutcome::Lost;
    }
    match kill_process_group(pid, Signal::KILL) {
        Ok(()) => KillOutcome::Signaled,
        Err(Errno::SRCH) => KillOutcome::Lost,
        Err(_) => KillOutcome::Failed,
    }
}

fn reap_after_abort(mut child: Child, outcome: KillOutcome) {
    match outcome {
        KillOutcome::Signaled => {
            let deadline = Instant::now() + REAP_GRACE;
            let mut delay = Duration::from_millis(1);
            loop {
                match child.try_wait() {
                    Ok(Some(_)) | Err(_) => return,
                    Ok(None) => {}
                }
                let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                    break;
                };
                if remaining.is_zero() {
                    break;
                }
                thread::sleep(delay.min(remaining));
                delay = (delay * 2).min(Duration::from_millis(20));
            }
            let _ = thread::Builder::new()
                .name("island-reap".to_owned())
                .spawn(move || {
                    let _ = child.wait();
                });
        }
        KillOutcome::Lost | KillOutcome::Failed => {
            if matches!(child.try_wait(), Ok(None)) {
                let _ = thread::Builder::new()
                    .name("island-reap".to_owned())
                    .spawn(move || {
                        let _ = child.wait();
                    });
            }
        }
    }
}

/// Whether it ended before `deadline`; it is left to be waited for.
pub fn wait_exit_nowait(pid: Pid, handle: Option<&OwnedFd>, deadline: Instant) -> io::Result<bool> {
    if let Some(handle) = handle {
        let mut fds = [PollFd::new(handle, PollFlags::IN)];
        loop {
            if crate::time::poll_until(&mut fds, deadline)? == 0 {
                return Ok(false);
            }
            let events = fds[0].revents();
            if events.contains(PollFlags::IN) {
                return Ok(true);
            }
            if events.intersects(PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL) {
                return Err(io::Error::other("pidfd poll failed"));
            }
        }
    }
    let mut delay = Duration::from_millis(1);
    loop {
        match poll_exit(pid) {
            Ok(true) => return Ok(true),
            Ok(false) => {}
            Err(Errno::INTR) if Instant::now() >= deadline => return Ok(false),
            Err(Errno::INTR) => continue,
            Err(error) => return Err(error.into()),
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return Ok(false);
        };
        if remaining.is_zero() {
            return Ok(false);
        }
        thread::sleep(delay.min(remaining));
        delay = (delay * 2).min(Duration::from_millis(20));
    }
}

fn spawn_reader(mut pipe: impl Read + Send + 'static) -> mpsc::Receiver<io::Result<Vec<u8>>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = pipe.read_to_end(&mut bytes).map(|_| bytes);
        let _ = sender.send(result);
    });
    receiver
}

fn recv_before(
    receiver: &mpsc::Receiver<io::Result<Vec<u8>>>,
    deadline: Instant,
) -> Result<io::Result<Vec<u8>>, mpsc::RecvTimeoutError> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    receiver.recv_timeout(remaining)
}

pub fn abort_child(child: Child, handle: Option<&OwnedFd>) {
    let outcome = kill_group(Pid::from_child(&child), handle);
    reap_after_abort(child, outcome);
}

pub fn output(program: &str, args: &[&str], timeout: Duration) -> Result<Output, String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(|error| format!("cannot launch {program}: {error}"))?;
    let pid = Pid::from_child(&child);
    let handle = pidfd_open(pid, PidfdFlags::empty()).ok();
    let Some(stdout) = child.stdout.take() else {
        abort_child(child, handle.as_ref());
        return Err(format!("{program} failed: missing stdout"));
    };
    let Some(stderr) = child.stderr.take() else {
        abort_child(child, handle.as_ref());
        return Err(format!("{program} failed: missing stderr"));
    };
    let stdout_rx = spawn_reader(stdout);
    let stderr_rx = spawn_reader(stderr);
    let deadline = Instant::now() + timeout;

    let stdout = match recv_before(&stdout_rx, deadline) {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(error)) => {
            abort_child(child, handle.as_ref());
            return Err(format!("{program} failed: {error}"));
        }
        Err(_) => {
            abort_child(child, handle.as_ref());
            return Err(format!("{program} timed out"));
        }
    };
    let stderr = match recv_before(&stderr_rx, deadline) {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(error)) => {
            abort_child(child, handle.as_ref());
            return Err(format!("{program} failed: {error}"));
        }
        Err(_) => {
            abort_child(child, handle.as_ref());
            return Err(format!("{program} timed out"));
        }
    };
    match wait_exit_nowait(pid, handle.as_ref(), deadline) {
        Ok(true) => {}
        Ok(false) => {
            abort_child(child, handle.as_ref());
            return Err(format!("{program} timed out"));
        }
        Err(error) => {
            abort_child(child, handle.as_ref());
            return Err(format!("{program} failed: {error}"));
        }
    }
    let status = child
        .wait()
        .map_err(|error| format!("{program} failed: {error}"))?;
    Ok(Output {
        success: status.success(),
        code: status.code(),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).trim().to_owned(),
    })
}

#[cfg(test)]
#[path = "run_test.rs"]
mod tests;
