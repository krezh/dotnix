//! HTTP requests to container engines over local Unix sockets.
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::cleanup::CleanupKind;

const TIMEOUT: Duration = Duration::from_secs(30 * 60);
const SCAN_TIMEOUT: Duration = Duration::from_secs(60);
const POLL_INTERVAL: Duration = Duration::from_millis(250);
const OUTPUT_LIMIT: usize = 32 * 1024 * 1024;

pub(super) struct Engine {
    pub kind: CleanupKind,
    pub prefix: &'static str,
    pub usage_path: &'static str,
}

impl Engine {
    pub(super) fn usage<T: DeserializeOwned>(
        &self,
        socket: &Path,
        cancellation: &AtomicBool,
    ) -> Result<T, String> {
        let body = self.request(socket, "GET", self.usage_path, cancellation)?;
        decode(&body, &format!("{} storage scan", self.kind.title()))
    }

    pub(super) fn remove_volume(
        &self,
        socket: &Path,
        name: &str,
        cancellation: &AtomicBool,
    ) -> Result<(), String> {
        let path = format!("volumes/{}", path_segment(name));
        self.request(socket, "DELETE", &path, cancellation)
            .map(|_| ())
    }

    pub(super) fn prune<T: DeserializeOwned>(
        &self,
        socket: &Path,
        path: &str,
        name: &str,
        cancellation: &AtomicBool,
    ) -> Result<T, String> {
        let body = self.request(socket, "POST", path, cancellation)?;
        decode(&body, name)
    }

    fn request(
        &self,
        socket: &Path,
        method: &str,
        path: &str,
        cancellation: &AtomicBool,
    ) -> Result<Vec<u8>, String> {
        if cancellation.load(Ordering::Relaxed) {
            return Err(crate::command::CANCELLED.to_owned());
        }
        let engine = self.kind.title();
        let prefix = self.prefix;
        let timeout = if method == "GET" {
            SCAN_TIMEOUT
        } else {
            TIMEOUT
        };
        let deadline = Instant::now() + timeout;
        let mut stream = UnixStream::connect(socket).map_err(|error| {
            format!("{engine} is not reachable at {}: {error}", socket.display())
        })?;
        let io_error = |error: std::io::Error| format!("{engine} request failed: {error}");
        stream
            .set_read_timeout(Some(POLL_INTERVAL))
            .map_err(io_error)?;
        stream
            .set_write_timeout(Some(SCAN_TIMEOUT))
            .map_err(io_error)?;
        write!(
            stream,
            "{method} /{prefix}/{path} HTTP/1.1\r\nHost: {engine}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
        )
        .map_err(io_error)?;

        let mut response = Vec::new();
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            if cancellation.load(Ordering::Relaxed) {
                return Err(crate::command::CANCELLED.to_owned());
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "{engine} did not respond within {} seconds",
                    timeout.as_secs()
                ));
            }
            match stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    response.extend_from_slice(&buffer[..read]);
                    if response.len() > OUTPUT_LIMIT {
                        return Err(format!("{engine} response exceeded the size limit"));
                    }
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                    ) => {}
                Err(error) => return Err(io_error(error)),
            }
        }
        parse_response(&response, self.kind)
    }
}

fn parse_response(response: &[u8], kind: CleanupKind) -> Result<Vec<u8>, String> {
    let engine = kind.title();
    let malformed = || format!("{engine} returned a malformed HTTP response");
    let split = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(malformed)?;
    let head = std::str::from_utf8(&response[..split]).map_err(|_| malformed())?;
    // A Docker context can point at Podman's compatibility socket.
    if kind == CleanupKind::Docker
        && head.lines().any(|line| {
            line.split_once(':')
                .is_some_and(|(key, _)| key.eq_ignore_ascii_case("Libpod-Api-Version"))
        })
    {
        return Err("This Docker socket serves Podman. Use the Podman category.".to_owned());
    }
    let raw_body = &response[split + 4..];
    let mut lines = head.split("\r\n");
    let status_line = lines.next().ok_or_else(malformed)?;
    let status: u16 = status_line
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or_else(malformed)?;
    let chunked = lines.any(|line| {
        line.split_once(':').is_some_and(|(name, value)| {
            name.trim().eq_ignore_ascii_case("transfer-encoding")
                && value.to_ascii_lowercase().contains("chunked")
        })
    });
    let body = if chunked {
        decode_chunked(raw_body).ok_or_else(malformed)?
    } else {
        raw_body.to_vec()
    };

    if (200..300).contains(&status) {
        return Ok(body);
    }
    #[derive(Deserialize)]
    struct ErrorBody {
        message: String,
    }
    Err(serde_json::from_slice::<ErrorBody>(&body)
        .map(|error| error.message)
        .unwrap_or_else(|_| status_line.to_owned()))
}

fn decode_chunked(mut input: &[u8]) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let line_end = input.windows(2).position(|window| window == b"\r\n")?;
        let size_line = std::str::from_utf8(&input[..line_end]).ok()?;
        let size_text = size_line.split(';').next()?.trim();
        let size = usize::from_str_radix(size_text, 16).ok()?;
        input = &input[line_end + 2..];
        if size == 0 {
            return Some(body);
        }
        body.extend_from_slice(input.get(..size)?);
        input = input.get(size..)?.strip_prefix(b"\r\n")?;
    }
}

fn decode<T: DeserializeOwned>(body: &[u8], name: &str) -> Result<T, String> {
    serde_json::from_slice(body).map_err(|error| format!("{name} returned invalid JSON: {error}"))
}

/// `name` as one segment of a request path.
fn path_segment(name: &str) -> String {
    name.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(test)]
#[path = "api_test.rs"]
mod tests;
