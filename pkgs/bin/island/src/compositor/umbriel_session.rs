//! What leaving the session asks of umbriel: its process, windows and layers, quitting, and the
//! window snapshots that say a window went.

use std::{
    io,
    mem::size_of,
    os::{fd::AsRawFd, unix::net::UnixStream},
};

use serde::Deserialize;
use serde_json::json;

use super::umbriel_ipc::{self, action, query};
use crate::wm::{Client, Layer};

#[derive(Deserialize)]
struct RawClient {
    id: String,
    #[serde(default)]
    app_id: String,
    #[serde(default)]
    title: String,
    /// -1 for an X11 window that names no process.
    pid: i32,
}

#[derive(Deserialize)]
struct RawLayer {
    #[serde(default)]
    namespace: String,
    pid: i32,
}

fn asked<T>(what: &str, answer: io::Result<T>) -> Result<T, String> {
    answer.map_err(|error| format!("cannot ask umbriel {what}: {error}"))
}

fn checked_peer_pid(
    length: libc::socklen_t,
    expected: libc::socklen_t,
    pid: libc::pid_t,
) -> Result<i32, String> {
    if length != expected {
        return Err("umbriel's socket returned truncated credentials".to_owned());
    }
    if pid <= 1 {
        return Err("umbriel's socket names no process".to_owned());
    }
    Ok(pid)
}

/// The process on the other end of umbriel's socket, as the kernel says.
pub fn process() -> Result<i32, String> {
    let stream = asked("for its process", umbriel_ipc::connect())?;
    let mut credentials = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let expected = libc::socklen_t::try_from(size_of::<libc::ucred>())
        .map_err(|_| "ucred size exceeds socklen_t".to_owned())?;
    let mut length = expected;
    // rustix's UCred requires a nonzero PID and hides the returned length.
    // A peer outside our PID namespace can have PID 0.
    // SAFETY: `credentials` is a `ucred` and `length` its size, as SO_PEERCRED fills.
    #[expect(unsafe_code)]
    let read = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut credentials).cast(),
            &raw mut length,
        )
    };
    if read != 0 {
        return Err(format!(
            "cannot ask umbriel for its process: {}",
            io::Error::last_os_error()
        ));
    }
    checked_peer_pid(length, expected, credentials.pid)
}

pub fn clients() -> Result<Vec<Client>, String> {
    let clients: Vec<RawClient> = asked("for windows", query("windows"))?;
    Ok(clients
        .into_iter()
        .map(|client| Client {
            address: client.id,
            class: client.app_id,
            title: client.title,
            pid: client.pid,
        })
        .collect())
}

pub fn layers() -> Result<Vec<Layer>, String> {
    let layers: Vec<RawLayer> = asked("for layers", query("layers"))?;
    Ok(layers
        .into_iter()
        .map(|layer| Layer {
            namespace: layer.namespace,
            pid: layer.pid,
        })
        .collect())
}

pub fn exit() -> Result<(), String> {
    asked(
        "to quit",
        action("session-quit", json!({ "skip_confirmation": true })),
    )
}

pub fn window_changes() -> Result<UnixStream, String> {
    asked("for window changes", umbriel_ipc::subscribe(&["windows"]))
}

#[cfg(test)]
#[path = "umbriel_session_test.rs"]
mod tests;
