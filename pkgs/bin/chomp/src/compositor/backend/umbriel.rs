use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    time::Duration,
};

use super::super::{CaptureHandle, TaggedWindow};

#[derive(Deserialize)]
struct Output {
    name: String,
    #[serde(default)]
    focused: bool,
}

#[derive(Deserialize)]
struct Window {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[derive(Deserialize)]
struct ListedWindow {
    id: String,
    #[serde(default)]
    app_id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    active: bool,
}

pub fn socket() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("UMBRIEL_SOCKET").filter(|path| !path.is_empty()) {
        return Some(path.into());
    }
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    let display = std::env::var("WAYLAND_DISPLAY")
        .ok()
        .filter(|display| !display.is_empty() && !display.contains('/'))?;
    Some(PathBuf::from(runtime).join(format!("umbriel-{display}.sock")))
}

pub fn get_active_monitor() -> Result<String> {
    query::<Vec<Output>>("outputs")?
        .into_iter()
        .find(|output| output.focused)
        .map(|output| output.name)
        .context("umbriel reported no focused output")
}

pub fn get_active_window() -> Result<String> {
    let window = query::<Window>("focused-window")?;
    Ok(format!(
        "{},{} {}x{}",
        window.x, window.y, window.w, window.h
    ))
}

/// Windows whose app ID matches one of `patterns`. A pattern ending in `*`
/// matches app IDs that start with the rest of it; any other must match whole.
pub fn get_matching_windows(patterns: &[String]) -> Result<Vec<TaggedWindow>> {
    Ok(matching_windows(query("windows")?, patterns))
}

fn matching_windows(windows: Vec<ListedWindow>, patterns: &[String]) -> Vec<TaggedWindow> {
    windows
        .into_iter()
        .filter(|window| !window.id.is_empty())
        .filter(|window| {
            patterns
                .iter()
                .any(|pattern| app_id_matches(pattern, &window.app_id))
        })
        .map(|window| TaggedWindow {
            address: window.id.clone(),
            capture_handle: CaptureHandle::Foreign(window.id),
            class: window.app_id,
            title: window.title,
            // umbriel keeps no focus history: the focused window comes first
            // and the rest tie, so focus leaving them keeps the current one.
            focus_history_id: if window.active { 0 } else { 1 },
        })
        .collect()
}

fn app_id_matches(pattern: &str, app_id: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => app_id.starts_with(prefix),
        None => app_id == pattern,
    }
}

fn query<T: serde::de::DeserializeOwned>(command: &str) -> Result<T> {
    let path = socket().context("umbriel's IPC socket is unknown")?;
    let mut stream = UnixStream::connect(&path)
        .with_context(|| format!("Failed to connect to umbriel at {}", path.display()))?;
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    writeln!(stream, "{}", json!({ "cmd": command }))?;
    let mut line = String::new();
    BufReader::new(stream)
        .read_line(&mut line)
        .with_context(|| format!("Failed to read umbriel {} response", command))?;
    let mut reply: Value = serde_json::from_str(&line)
        .with_context(|| format!("Failed to parse umbriel {} response", command))?;
    if let Some(error) = reply.get("err") {
        bail!("umbriel {} failed: {}", command, error);
    }
    serde_json::from_value(reply["ok"].take())
        .with_context(|| format!("Failed to parse umbriel {} response", command))
}

#[cfg(test)]
#[path = "umbriel_test.rs"]
mod tests;
