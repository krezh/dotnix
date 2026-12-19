use std::collections::VecDeque;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use rustix::{
    io::Errno,
    process::{
        Pid, Signal, WaitId, WaitIdOptions, WaitIdStatus, getpgid, kill_process_group,
        test_kill_process_group, waitid,
    },
};

pub const CANCELLED: &str = "operation cancelled";

const TERMINATION_GRACE: Duration = Duration::from_millis(500);
const REAP_GRACE: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KillOutcome {
    Signaled,
    Lost,
    Failed,
}

#[derive(Clone, Copy)]
pub struct OutputLimits {
    pub stdout: usize,
    pub stderr: usize,
}

#[derive(Clone, Copy)]
pub struct CommandInput<'a> {
    pub bytes: &'a [u8],
    pub limits: OutputLimits,
}

#[derive(Clone, Copy)]
struct RunOptions<'a> {
    timeout: Duration,
    limits: OutputLimits,
    input: Option<&'a [u8]>,
}

pub fn run(
    command: &mut Command,
    name: &str,
    cancellation: &AtomicBool,
    timeout: Duration,
    limits: OutputLimits,
    stderr_line: impl FnMut(&str),
    error_detail: impl FnOnce(&[u8]) -> String,
) -> Result<Output, String> {
    run_inner(
        command,
        name,
        cancellation,
        RunOptions {
            timeout,
            limits,
            input: None,
        },
        stderr_line,
        error_detail,
    )
}

pub fn run_with_input(
    command: &mut Command,
    name: &str,
    cancellation: &AtomicBool,
    timeout: Duration,
    input: CommandInput<'_>,
    stderr_line: impl FnMut(&str),
    error_detail: impl FnOnce(&[u8]) -> String,
) -> Result<Output, String> {
    run_inner(
        command,
        name,
        cancellation,
        RunOptions {
            timeout,
            limits: input.limits,
            input: Some(input.bytes),
        },
        stderr_line,
        error_detail,
    )
}

fn run_inner(
    command: &mut Command,
    name: &str,
    cancellation: &AtomicBool,
    options: RunOptions<'_>,
    mut stderr_line: impl FnMut(&str),
    error_detail: impl FnOnce(&[u8]) -> String,
) -> Result<Output, String> {
    let RunOptions {
        timeout,
        limits,
        input,
    } = options;
    command
        .process_group(0)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| format!("failed to run {name}: {error}"))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or("failed to capture command stdout")?;
    let stderr = child
        .stderr
        .take()
        .ok_or("failed to capture command stderr")?;
    let stdout_limit = limits.stdout;
    let stdout_reader = thread::spawn(move || read_bounded(&mut stdout, stdout_limit));
    let (line_sender, line_receiver) = mpsc::channel();
    let stderr_limit = limits.stderr;
    let stderr_reader = thread::spawn(move || read_stderr(stderr, line_sender, stderr_limit));
    if let Some(input) = input {
        let mut stdin = child.stdin.take().ok_or("failed to open command stdin")?;
        if let Err(error) = stdin.write_all(input) {
            terminate_and_discard(child, stdout_reader, stderr_reader);
            return Err(format!("failed to write {name} stdin: {error}"));
        }
    }

    let started = Instant::now();
    let mut leader_exited = false;
    // Short commands finish within milliseconds; start polling fast and back off to 50 ms.
    let mut poll = Duration::from_millis(1);
    loop {
        while let Ok(line) = line_receiver.try_recv() {
            stderr_line(&line);
        }
        if cancellation.load(Ordering::Relaxed) {
            terminate_and_discard(child, stdout_reader, stderr_reader);
            return Err(CANCELLED.to_owned());
        }
        if started.elapsed() >= timeout {
            terminate_and_discard(child, stdout_reader, stderr_reader);
            return Err(format!(
                "{name} timed out after {} seconds",
                timeout.as_secs()
            ));
        }
        if !leader_exited {
            match observe_leader(&child) {
                Ok(LeaderState::Exited) => leader_exited = true,
                Ok(LeaderState::Running) => {}
                Ok(LeaderState::Lost) => {
                    discard_readers(stdout_reader, stderr_reader);
                    return Err(format!(
                        "failed while waiting for {name}: child process was reaped externally"
                    ));
                }
                Err(error) => {
                    terminate_and_discard(child, stdout_reader, stderr_reader);
                    return Err(format!("failed while waiting for {name}: {error}"));
                }
            }
        }
        if leader_exited && stdout_reader.is_finished() && stderr_reader.is_finished() {
            break;
        }
        thread::sleep(poll);
        poll = (poll * 2).min(Duration::from_millis(50));
    }
    let status = child
        .wait()
        .map_err(|error| format!("failed while waiting for {name}: {error}"))?;

    let stdout = stdout_reader
        .join()
        .map_err(|_| format!("failed to join {name} stdout reader"))?
        .map_err(|error| format!("failed to read {name} stdout: {error}"))?;
    let stderr = stderr_reader
        .join()
        .map_err(|_| format!("failed to join {name} stderr reader"))?
        .map_err(|error| format!("failed to read {name} stderr: {error}"))?;
    while let Ok(line) = line_receiver.try_recv() {
        stderr_line(&line);
    }
    let BoundedOutput {
        bytes: stdout,
        exceeded,
    } = stdout;
    let output = Output {
        status,
        stdout,
        stderr,
    };
    if !output.status.success() {
        let detail = if output.stderr.is_empty() {
            &output.stdout
        } else {
            &output.stderr
        };
        Err(format!("{name} failed:\n{}", error_detail(detail)))
    } else if exceeded {
        Err(format!(
            "{name} stdout exceeded the {}-byte limit",
            limits.stdout
        ))
    } else {
        Ok(output)
    }
}

/// Output as a terminal would have shown it: each `\r` returns to the start of its line, so what
/// follows writes over what was there.
pub fn terminal_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(|line| {
            let mut shown: Vec<char> = Vec::new();
            for part in line.split('\r') {
                for (column, character) in part.chars().enumerate() {
                    match shown.get_mut(column) {
                        Some(cell) => *cell = character,
                        None => shown.push(character),
                    }
                }
            }
            shown.into_iter().collect::<String>().trim_end().to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

struct BoundedOutput {
    bytes: Vec<u8>,
    exceeded: bool,
}

fn read_bounded(reader: &mut impl Read, limit: usize) -> std::io::Result<BoundedOutput> {
    let mut bytes = Vec::with_capacity(limit.min(64 * 1024));
    let mut buffer = [0; 8192];
    let mut exceeded = false;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        let remaining = limit.saturating_sub(bytes.len());
        bytes.extend_from_slice(&buffer[..read.min(remaining)]);
        exceeded |= read > remaining;
    }
    Ok(BoundedOutput { bytes, exceeded })
}

fn read_stderr(
    mut reader: impl Read,
    line_sender: mpsc::Sender<String>,
    limit: usize,
) -> std::io::Result<Vec<u8>> {
    let mut tail = VecDeque::with_capacity(limit.min(64 * 1024));
    let mut line = Vec::with_capacity(limit.min(8192));
    let line_limit = limit.min(1024 * 1024);
    let mut buffer = [0; 8192];
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        push_tail(&mut tail, &buffer[..read], limit);
        let mut start = 0;
        while start < read {
            let end = buffer[start..read]
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(read, |position| start + position);
            let remaining = line_limit.saturating_sub(line.len());
            line.extend_from_slice(&buffer[start..end.min(start + remaining)]);
            if end == read {
                break;
            }
            let text = String::from_utf8_lossy(&line).trim_end().to_owned();
            let _ = line_sender.send(text);
            line.clear();
            start = end + 1;
        }
    }
    if !line.is_empty() {
        let text = String::from_utf8_lossy(&line).trim_end().to_owned();
        let _ = line_sender.send(text);
    }
    Ok(tail.into_iter().collect())
}

fn push_tail(tail: &mut VecDeque<u8>, bytes: &[u8], limit: usize) {
    if bytes.len() >= limit {
        tail.clear();
        tail.extend(bytes[bytes.len() - limit..].iter().copied());
        return;
    }
    let excess = tail.len().saturating_add(bytes.len()).saturating_sub(limit);
    tail.drain(..excess);
    tail.extend(bytes.iter().copied());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LeaderState {
    Running,
    Exited,
    Lost,
}

fn child_pid(child: &Child) -> Option<Pid> {
    i32::try_from(child.id()).ok().and_then(Pid::from_raw)
}

fn classify_waitid(result: Result<Option<WaitIdStatus>, Errno>) -> Result<LeaderState, Errno> {
    match result {
        Ok(Some(_)) => Ok(LeaderState::Exited),
        Ok(None) => Ok(LeaderState::Running),
        Err(Errno::CHILD) => Ok(LeaderState::Lost),
        Err(error) => Err(error),
    }
}

fn observe_leader(child: &Child) -> Result<LeaderState, Errno> {
    let Some(pid) = child_pid(child) else {
        return Ok(LeaderState::Lost);
    };
    loop {
        match waitid(
            WaitId::Pid(pid),
            WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT,
        ) {
            Err(Errno::INTR) => continue,
            other => return classify_waitid(other),
        }
    }
}

fn leader_is_owned(state: Result<LeaderState, Errno>) -> bool {
    matches!(state, Ok(LeaderState::Running | LeaderState::Exited))
}

fn group_is_gone(process_group: Pid) -> bool {
    matches!(test_kill_process_group(process_group), Err(Errno::SRCH))
}

fn other_group_member_present(leader: Pid) -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return true;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            return true;
        };
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<i32>().ok())
            .and_then(Pid::from_raw)
        else {
            continue;
        };
        if pid == leader {
            continue;
        }
        match getpgid(Some(pid)) {
            Ok(pgid) if pgid == leader => return true,
            Ok(_) | Err(Errno::SRCH) => continue,
            Err(_) => return true,
        }
    }
    false
}

fn only_zombie_leader_remains(child: &Child, process_group: Pid) -> bool {
    observe_leader(child) == Ok(LeaderState::Exited)
        && !other_group_member_present(process_group)
        && observe_leader(child) == Ok(LeaderState::Exited)
}

fn signal_for_termination(child: &mut Child) -> KillOutcome {
    let Some(process_group) = child_pid(child) else {
        return match child.kill() {
            Ok(()) => KillOutcome::Signaled,
            Err(_) => KillOutcome::Failed,
        };
    };
    if !leader_is_owned(observe_leader(child)) {
        return KillOutcome::Lost;
    }

    match kill_process_group(process_group, Signal::TERM) {
        Ok(()) => {}
        Err(Errno::SRCH) => {
            if !leader_is_owned(observe_leader(child)) {
                return KillOutcome::Lost;
            }
            return match child.kill() {
                Ok(()) => KillOutcome::Signaled,
                Err(_) => KillOutcome::Failed,
            };
        }
        Err(_) => return KillOutcome::Failed,
    }
    let deadline = Instant::now() + TERMINATION_GRACE;
    let mut delay = Duration::from_millis(5);
    while Instant::now() < deadline {
        if group_is_gone(process_group) {
            return KillOutcome::Signaled;
        }
        if only_zombie_leader_remains(child, process_group) {
            break;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        thread::sleep(delay.min(remaining));
        delay = (delay * 2).min(Duration::from_millis(20));
    }
    if !leader_is_owned(observe_leader(child)) {
        return KillOutcome::Lost;
    }
    match kill_process_group(process_group, Signal::KILL) {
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
                .name("molt-reap".to_owned())
                .spawn(move || {
                    let _ = child.wait();
                });
        }
        KillOutcome::Lost | KillOutcome::Failed => {
            if matches!(child.try_wait(), Ok(None)) {
                let _ = thread::Builder::new()
                    .name("molt-reap".to_owned())
                    .spawn(move || {
                        let _ = child.wait();
                    });
            }
        }
    }
}

fn terminate(mut child: Child) {
    let outcome = signal_for_termination(&mut child);
    reap_after_abort(child, outcome);
}

fn discard_readers(
    stdout: thread::JoinHandle<std::io::Result<BoundedOutput>>,
    stderr: thread::JoinHandle<std::io::Result<Vec<u8>>>,
) {
    let deadline = Instant::now() + Duration::from_millis(100);
    while (!stdout.is_finished() || !stderr.is_finished()) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    if stdout.is_finished() {
        let _ = stdout.join();
    }
    if stderr.is_finished() {
        let _ = stderr.join();
    }
}

fn terminate_and_discard(
    child: Child,
    stdout: thread::JoinHandle<std::io::Result<BoundedOutput>>,
    stderr: thread::JoinHandle<std::io::Result<Vec<u8>>>,
) {
    terminate(child);
    discard_readers(stdout, stderr);
}

#[cfg(test)]
#[path = "command_test.rs"]
mod tests;
