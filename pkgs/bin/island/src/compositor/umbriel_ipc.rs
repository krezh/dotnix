//! Asking umbriel over its socket: one JSON line out, one back, within a second or not at all.

use std::{
    env,
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    time::Duration,
};

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::paths;

/// umbriel answers well within this, unless it is stuck; nothing waits on it longer.
const ANSWER_WITHIN: Duration = Duration::from_secs(1);
/// Larger than any answer umbriel gives, even with hundreds of windows.
const MOST: u64 = 16 * 1024 * 1024;

/// `UMBRIEL_SOCKET`, or where umbriel puts it for this Wayland display.
pub fn socket() -> Option<PathBuf> {
    if let Some(path) = env::var_os("UMBRIEL_SOCKET").filter(|path| !path.is_empty()) {
        return Some(path.into());
    }
    let display = env::var("WAYLAND_DISPLAY").ok().filter(|display| {
        !display.is_empty() && !display.contains('/') && display != "." && display != ".."
    })?;
    Some(paths::runtime_root()?.join(format!("umbriel-{display}.sock")))
}

pub fn connect() -> io::Result<UnixStream> {
    UnixStream::connect(socket().ok_or_else(|| io::Error::other("no umbriel socket"))?)
}

/// A connection subscribed to `families`, each of whose snapshots comes as a line.
pub fn subscribe(families: &[&str]) -> io::Result<UnixStream> {
    let mut stream = connect()?;
    stream.set_write_timeout(Some(ANSWER_WITHIN))?;
    let mut text = json!({ "cmd": "subscribe", "events": families }).to_string();
    text.push('\n');
    stream.write_all(text.as_bytes())?;
    Ok(stream)
}

/// Reads one line of at most [`MOST`] bytes.
fn line<R: BufRead>(reader: &mut R) -> io::Result<String> {
    let mut line = String::new();
    match Read::take(reader, MOST).read_line(&mut line)? {
        0 => Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "umbriel hung up",
        )),
        _ if !line.ends_with('\n') => Err(io::Error::other("umbriel's answer is too long")),
        _ => Ok(line),
    }
}

/// Sends `request` and gives what umbriel answers under `ok`, or its `err` as the error.
pub fn request(request: &Value) -> io::Result<Value> {
    let mut stream = connect()?;
    stream.set_write_timeout(Some(ANSWER_WITHIN))?;
    stream.set_read_timeout(Some(ANSWER_WITHIN))?;
    let mut text = request.to_string();
    text.push('\n');
    stream.write_all(text.as_bytes())?;
    let reply: Value =
        serde_json::from_str(&line(&mut BufReader::new(stream))?).map_err(io::Error::other)?;
    match reply {
        Value::Object(mut reply) => {
            if let Some(error) = reply.remove("err") {
                Err(io::Error::other(
                    error
                        .as_str()
                        .map_or_else(|| error.to_string(), str::to_owned),
                ))
            } else {
                reply
                    .remove("ok")
                    .ok_or_else(|| io::Error::other("umbriel answered neither ok nor err"))
            }
        }
        _ => Err(io::Error::other("umbriel's answer is not an object")),
    }
}

pub fn query<T: DeserializeOwned>(command: &str) -> io::Result<T> {
    serde_json::from_value(request(&json!({ "cmd": command }))?).map_err(io::Error::other)
}

/// Runs an action, such as `window-focus`, with its typed `fields`.
pub fn action(name: &str, fields: Value) -> io::Result<()> {
    let mut request = json!({ "cmd": "action", "action": name });
    if let (Value::Object(request), Value::Object(fields)) = (&mut request, fields) {
        request.extend(fields);
    }
    self::request(&request).map(drop)
}

/// The active value of a config key, such as `layout.gap`.
pub fn config(key: &str) -> io::Result<Value> {
    let mut reply = request(&json!({ "cmd": "config-get", "args": [key] }))?;
    Ok(reply["value"].take())
}

/// One snapshot of a subscribed family, as `{"event": …, "data": …}`.
pub struct Event {
    pub event: String,
    pub data: Value,
}

pub struct Events(BufReader<UnixStream>);

impl Events {
    pub fn subscribe(families: &[&str]) -> io::Result<Self> {
        Ok(Self(BufReader::new(subscribe(families)?)))
    }

    /// Blocks for the next event.
    pub fn next(&mut self) -> io::Result<Event> {
        let mut event: Value =
            serde_json::from_str(&line(&mut self.0)?).map_err(io::Error::other)?;
        if let Some(error) = event.get("err") {
            return Err(io::Error::other(error.to_string()));
        }
        let Value::String(name) = event["event"].take() else {
            return Err(io::Error::other("an umbriel event without a name"));
        };
        Ok(Event {
            event: name,
            data: event["data"].take(),
        })
    }

    /// More events are already read in, so a burst can be taken whole before acting on it.
    pub fn pending(&self) -> bool {
        !self.0.buffer().is_empty()
    }
}
