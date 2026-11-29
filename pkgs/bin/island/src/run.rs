use std::{
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::process::CommandExt,
    },
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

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

/// A handle on the child itself, which no later process with its pid can be mistaken for.
fn pidfd(pid: i32) -> Option<OwnedFd> {
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    let fd = i32::try_from(fd).ok().filter(|fd| *fd >= 0)?;
    // A new descriptor, which the returned one then owns.
    Some(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// Kills the child and everything it started, unless it already ended and was reaped.
fn kill(pid: i32, child: Option<&OwnedFd>) {
    let alive = child.is_none_or(|child| {
        let signalled = unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                child.as_raw_fd(),
                libc::SIGKILL,
                std::ptr::null::<libc::siginfo_t>(),
                0,
            )
        };
        signalled == 0
    });
    if alive {
        // Its own group, which it leads: what it started is killed with it.
        unsafe { libc::kill(-pid, libc::SIGKILL) };
    }
}

pub fn output(program: &str, args: &[&str], timeout: Duration) -> Result<Output, String> {
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .map_err(|error| format!("cannot launch {program}: {error}"))?;
    let pid = i32::try_from(child.id()).ok();
    let handle = pid.and_then(pidfd);
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(child.wait_with_output());
    });
    match receiver.recv_timeout(timeout) {
        Ok(Ok(output)) => Ok(Output {
            success: output.status.success(),
            code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        }),
        Ok(Err(error)) => Err(format!("{program} failed: {error}")),
        Err(_) => {
            if let Some(pid) = pid {
                kill(pid, handle.as_ref());
            }
            Err(format!("{program} timed out"))
        }
    }
}
