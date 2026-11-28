use std::collections::VecDeque;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

pub const CANCELLED: &str = "operation cancelled";

const TERMINATION_GRACE: Duration = Duration::from_millis(500);
const SIGTERM: i32 = 15;
const SIGKILL: i32 = 9;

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

unsafe extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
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
            terminate_and_discard(&mut child, stdout_reader, stderr_reader);
            return Err(format!("failed to write {name} stdin: {error}"));
        }
    }

    let started = Instant::now();
    let mut status = None;
    // Short commands finish within milliseconds; start polling fast and back off to 50 ms.
    let mut poll = Duration::from_millis(1);
    let status = loop {
        while let Ok(line) = line_receiver.try_recv() {
            stderr_line(&line);
        }
        if cancellation.load(Ordering::Relaxed) {
            terminate_and_discard(&mut child, stdout_reader, stderr_reader);
            return Err(CANCELLED.to_owned());
        }
        if started.elapsed() >= timeout {
            terminate_and_discard(&mut child, stdout_reader, stderr_reader);
            return Err(format!(
                "{name} timed out after {} seconds",
                timeout.as_secs()
            ));
        }
        if status.is_none() {
            match child.try_wait() {
                Ok(Some(exit_status)) => status = Some(exit_status),
                Ok(None) => {}
                Err(error) => {
                    terminate_and_discard(&mut child, stdout_reader, stderr_reader);
                    return Err(format!("failed while waiting for {name}: {error}"));
                }
            }
        }
        if let Some(exit_status) = status
            && stdout_reader.is_finished()
            && stderr_reader.is_finished()
        {
            break exit_status;
        }
        thread::sleep(poll);
        poll = (poll * 2).min(Duration::from_millis(50));
    };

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

fn terminate(child: &mut Child) {
    let Ok(process_group) = i32::try_from(child.id()) else {
        let _ = child.kill();
        let _ = child.wait();
        return;
    };

    signal_group(process_group, SIGTERM);
    let deadline = Instant::now() + TERMINATION_GRACE;
    while Instant::now() < deadline {
        let _ = child.try_wait();
        if !signal_group(process_group, 0) {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    signal_group(process_group, SIGKILL);
    let _ = child.wait();
}

fn signal_group(process_group: i32, signal: i32) -> bool {
    // Negative PIDs address the process group created by `process_group(0)`.
    unsafe { kill(-process_group, signal) == 0 }
}

fn terminate_and_discard(
    child: &mut Child,
    stdout: thread::JoinHandle<std::io::Result<BoundedOutput>>,
    stderr: thread::JoinHandle<std::io::Result<Vec<u8>>>,
) {
    terminate(child);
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

#[cfg(test)]
mod tests {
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
}
