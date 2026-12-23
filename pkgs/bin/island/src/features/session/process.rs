//! Processes as `/proc` and pidfds see them, so a process is still the one found even once its
//! number is reused.

use std::{
    collections::HashSet,
    fs,
    os::fd::OwnedFd,
    time::{Duration, Instant},
};

use rustix::{
    event::{EventfdFlags, PollFd, PollFlags, eventfd, poll},
    io::{self, Errno, retry_on_intr},
    process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal},
};

/// A process by its number and when it started, which no later one with that number shares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Identity {
    pub pid: i32,
    pub started: u64,
}

pub struct Process {
    pub identity: Identity,
    fd: OwnedFd,
}

pub struct Stat {
    pub identity: Identity,
    pub parent: i32,
    pub name: String,
    pub dead: bool,
}

impl Process {
    /// `None` if it has already gone.
    pub fn open(pid: i32) -> Result<Option<Self>, String> {
        Ok(Self::open_for(pid, None)?.map(|(found, _)| found))
    }

    pub fn open_for(
        pid: i32,
        expected: Option<Identity>,
    ) -> Result<Option<(Self, String)>, String> {
        let Some(before) = stat(pid)? else {
            return Ok(None);
        };
        if before.dead {
            return Ok(None);
        }
        if let Some(expected) = expected
            && before.identity != expected
        {
            return Ok(None);
        }
        let Some(target) = Pid::from_raw(pid) else {
            return Ok(None);
        };
        let fd = match pidfd_open(target, PidfdFlags::empty()) {
            Ok(fd) => fd,
            Err(Errno::SRCH) => return Ok(None),
            Err(error) => return Err(format!("cannot follow process {pid}: {error}")),
        };
        let Some(after) = stat(pid)? else {
            return Ok(None);
        };
        if after.dead || before.identity != after.identity {
            if expected.is_some() {
                return Ok(None);
            }
            return Err(format!("process {pid} changed while it was looked at"));
        }
        Ok(Some((
            Self {
                identity: before.identity,
                fd,
            },
            after.name,
        )))
    }

    pub fn fd(&self) -> PollFd<'_> {
        PollFd::new(&self.fd, PollFlags::IN)
    }

    pub fn alive(&self) -> Result<bool, String> {
        Ok(!readable(self.fd(), Duration::ZERO)?)
    }

    pub fn signal(&self, signal: Signal) -> Result<(), String> {
        // The pidfd stays with the process it was opened on, even if its number is reused.
        match pidfd_send_signal(&self.fd, signal) {
            Ok(()) | Err(Errno::SRCH) => Ok(()),
            Err(error) => Err(format!(
                "cannot signal process {}: {error}",
                self.identity.pid
            )),
        }
    }
}

/// Whether `fd` becomes readable within `timeout`.
fn readable(fd: PollFd<'_>, timeout: Duration) -> Result<bool, String> {
    let mut fds = [fd];
    wait(&mut fds, Some(Instant::now() + timeout))?;
    Ok(fds[0]
        .revents()
        .intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR))
}

/// Waits for any descriptor to wake, indefinitely if there is no deadline.
pub fn wait(fds: &mut [PollFd<'_>], until: Option<Instant>) -> Result<(), String> {
    let ready = match until {
        Some(deadline) => crate::time::poll_until(fds, deadline),
        None => retry_on_intr(|| poll(fds, None)),
    }
    .map_err(|error| format!("cannot wait: {error}"))?;
    if ready != 0 && fds.iter().any(|fd| fd.revents().contains(PollFlags::NVAL)) {
        return Err("a descriptor waited on became invalid".to_owned());
    }
    Ok(())
}

pub fn stat(pid: i32) -> Result<Option<Stat>, String> {
    match fs::read(format!("/proc/{pid}/stat")) {
        Ok(line) => parse_stat(pid, &String::from_utf8_lossy(&line)).map(Some),
        Err(error)
            if matches!(
                Errno::from_io_error(&error),
                Some(Errno::NOENT | Errno::SRCH)
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(format!("cannot look at process {pid}: {error}")),
    }
}

pub fn parse_stat(pid: i32, line: &str) -> Result<Stat, String> {
    let invalid = || format!("cannot read /proc/{pid}/stat");
    let start = line.find('(').ok_or_else(invalid)?;
    let end = line
        .rfind(')')
        .filter(|end| *end > start)
        .ok_or_else(invalid)?;
    let mut fields = line[end + 1..].split_whitespace();
    let state = fields.next().ok_or_else(invalid)?;
    let parent = fields
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(invalid)?;
    let started = fields
        .nth(17)
        .and_then(|value| value.parse().ok())
        .ok_or_else(invalid)?;
    Ok(Stat {
        identity: Identity { pid, started },
        parent,
        name: line[start + 1..end].to_owned(),
        dead: matches!(state, "Z" | "X" | "x"),
    })
}

/// This process and every one above it.
pub fn ancestors() -> Result<HashSet<i32>, String> {
    let mut found = HashSet::new();
    let mut pid = std::process::id() as i32;
    while pid > 0 && found.insert(pid) {
        let stat =
            stat(pid)?.ok_or_else(|| format!("process {pid} went while it was looked at"))?;
        pid = stat.parent;
    }
    Ok(found)
}

/// Every living process `parent` started.
pub fn children_of(parent: i32) -> Result<Vec<Stat>, String> {
    let entries =
        fs::read_dir("/proc").map_err(|error| format!("cannot list processes: {error}"))?;
    let mut children = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot list processes: {error}"))?;
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<i32>().ok())
        else {
            continue;
        };
        if let Some(stat) = stat(pid)?
            && stat.parent == parent
            && !stat.dead
        {
            children.push(stat);
        }
    }
    Ok(children)
}

/// Wakes a thread waiting with [`wait`] from another.
pub struct Bell(OwnedFd);

impl Bell {
    pub fn new() -> Result<Self, String> {
        eventfd(0, EventfdFlags::NONBLOCK | EventfdFlags::CLOEXEC)
            .map(Self)
            .map_err(|_| "cannot make an eventfd".to_owned())
    }

    pub fn fd(&self) -> PollFd<'_> {
        PollFd::new(&self.0, PollFlags::IN)
    }

    pub fn ring(&self) {
        let one = 1_u64.to_ne_bytes();
        if let Err(error) = retry_on_intr(|| io::write(&self.0, &one))
            && error != Errno::WOULDBLOCK
        {
            tracing::warn!("cannot ring session bell: {error}");
        }
    }

    pub fn quiet(&self) {
        let mut count = [0_u8; 8];
        if let Err(error) = retry_on_intr(|| io::read(&self.0, &mut count[..]))
            && error != Errno::WOULDBLOCK
        {
            tracing::warn!("cannot quiet session bell: {error}");
        }
    }
}

#[cfg(test)]
#[path = "process_test.rs"]
mod tests;
