//! A program that runs for as long as it takes and says how it goes line by line, where
//! [`crate::run`] is for one that answers once. It runs in a group of its own, is only ever
//! signalled through a handle no other program can take over, and is stopped when let go of.

#![forbid(unsafe_code)]

use std::{
    io::{Read, Write},
    os::{fd::OwnedFd, unix::process::CommandExt},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use rustix::{
    event::{PollFd, PollFlags, poll},
    io::retry_on_intr,
    process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal},
};
use tracing::warn;

use crate::{
    launch::PRIVATE_ENV,
    run::{abort_child, kill_group, wait_exit_nowait},
    supervisor,
};

/// How long one asked to stop has to put its work in order.
const STOP_WITHIN: Duration = Duration::from_secs(10);
/// A longer line is no news, and is not kept.
const LINE_MOST: usize = 16 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum Said {
    Line(String),
    /// Always the last, with the code it gave unless a signal ended it.
    Ended(Option<i32>),
}

/// Stopped when dropped.
pub struct Running {
    pid: Pid,
    handle: Arc<OwnedFd>,
    stopping: AtomicBool,
}

impl Running {
    /// Asks it to stop, and makes it once it has had its time. [`Said::Ended`] says when it has.
    pub fn stop(&self) {
        if self.stopping.swap(true, Ordering::Relaxed) {
            return;
        }
        // One that ended already is not found.
        let _ = pidfd_send_signal(&self.handle, Signal::TERM);
        let (pid, handle) = (self.pid, Arc::clone(&self.handle));
        supervisor::spawn("island-stop-program", move || {
            let deadline = Instant::now() + STOP_WITHIN;
            if !matches!(wait_exit_nowait(pid, Some(&handle), deadline), Ok(true)) {
                warn!(
                    pid = pid.as_raw_nonzero(),
                    "a program did not stop, ending it"
                );
                kill_group(pid, Some(&handle));
            }
        });
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Splits what arrives into lines, which a carriage return ends too.
#[derive(Default)]
struct Lines {
    line: Vec<u8>,
    too_long: bool,
}

impl Lines {
    fn take(&mut self, bytes: &[u8], mut each: impl FnMut(String)) {
        for &byte in bytes {
            if byte == b'\n' || byte == b'\r' {
                self.end(&mut each);
            } else if self.line.len() < LINE_MOST {
                self.line.push(byte);
            } else {
                self.too_long = true;
            }
        }
    }

    fn end(&mut self, mut each: impl FnMut(String)) {
        let line = std::mem::take(&mut self.line);
        if !std::mem::take(&mut self.too_long) && !line.is_empty() {
            each(String::from_utf8_lossy(&line).into_owned());
        }
    }
}

/// Reads until it has ended and nothing it left behind can still write.
fn follow(stdout: &mut ChildStdout, pid: Pid, handle: &OwnedFd, mut each: impl FnMut(String)) {
    let mut lines = Lines::default();
    let mut chunk = [0_u8; 4096];
    let mut ended = false;
    loop {
        let mut fds = [
            PollFd::new(&*stdout, PollFlags::IN),
            PollFd::new(handle, PollFlags::IN),
        ];
        // Once it has ended only what is still in the pipe counts.
        let watched = if ended { &mut fds[..1] } else { &mut fds[..] };
        if retry_on_intr(|| poll(watched, None)).is_err() {
            break;
        }
        let over = !ended && !fds[1].revents().is_empty();
        let said = !fds[0].revents().is_empty();
        if over {
            ended = true;
            // While it is not waited for its group's number stays its own.
            kill_group(pid, Some(handle));
        }
        if said {
            match stdout.read(&mut chunk) {
                Ok(0) => break,
                Ok(read) => lines.take(&chunk[..read], &mut each),
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
    }
    lines.end(&mut each);
}

/// It may have closed its output before it ends.
fn finish(mut child: Child, pid: Pid, handle: &OwnedFd) -> Option<i32> {
    let mut fds = [PollFd::new(handle, PollFlags::IN)];
    let _ = retry_on_intr(|| poll(&mut fds, None));
    kill_group(pid, Some(handle));
    child.wait().ok().and_then(|status| status.code())
}

/// Starts `program`, which is given `input` and then nothing more to read. What it says on stdout
/// goes to `tell` on a thread of its own.
pub fn start(
    program: &str,
    args: &[String],
    input: &str,
    mut tell: impl FnMut(Said) + Send + 'static,
) -> Result<Running, String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    for private in PRIVATE_ENV {
        command.env_remove(private);
    }
    let failed = |error: &dyn std::fmt::Display| format!("{program} did not start: {error}");
    let mut child = command.spawn().map_err(|error| failed(&error))?;
    let pid = Pid::from_child(&child);
    let handle = match pidfd_open(pid, PidfdFlags::empty()) {
        Ok(handle) => Arc::new(handle),
        Err(error) => {
            abort_child(child, None);
            return Err(failed(&error));
        }
    };
    let (Some(mut stdin), Some(mut stdout)) = (child.stdin.take(), child.stdout.take()) else {
        abort_child(child, Some(&handle));
        return Err(failed(&"it has no input or output"));
    };
    let held = Arc::clone(&handle);
    let input = input.to_owned();
    let following = std::thread::Builder::new()
        .name("island-follow-program".to_owned())
        .spawn(move || {
            // One that ended without reading it says so by its code.
            let _ = stdin.write_all(input.as_bytes());
            drop(stdin);
            follow(&mut stdout, pid, &held, |line| tell(Said::Line(line)));
            tell(Said::Ended(finish(child, pid, &held)));
        });
    let running = Running {
        pid,
        handle,
        stopping: AtomicBool::new(false),
    };
    // Dropped on failure, which stops it.
    following.map_err(|error| failed(&error))?;
    Ok(running)
}

#[cfg(test)]
#[path = "running_test.rs"]
mod tests;
