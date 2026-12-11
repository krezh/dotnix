//! What leaving the session asks of Hyprland: its process, windows and layers, exiting, and the
//! events that say a window went.

use std::{collections::HashMap, fs, os::unix::net::UnixStream};

use serde::{Deserialize, de::DeserializeOwned};

use super::hyprctl;
use crate::wm::{Client, Layer};

#[derive(Deserialize)]
struct RawClient {
    address: String,
    class: String,
    title: String,
    pid: i32,
}

#[derive(Deserialize)]
struct RawLayer {
    address: String,
    namespace: String,
    pid: i32,
}

#[derive(Deserialize)]
struct RawLayers {
    levels: HashMap<String, Vec<RawLayer>>,
}

fn query<T: DeserializeOwned>(command: &str) -> Result<T, String> {
    hyprctl::query(command).map_err(|error| format!("cannot ask Hyprland {command}: {error}"))
}

pub fn process() -> Result<i32, String> {
    let lock = fs::read_to_string(hyprctl::socket_dir()?.join("hyprland.lock"))
        .map_err(|error| format!("cannot read hyprland.lock: {error}"))?;
    parse_lock(&lock)
}

pub fn clients() -> Result<Vec<Client>, String> {
    let clients: Vec<RawClient> = query("j/clients")?;
    clients
        .into_iter()
        .map(|client| {
            check_address(&client.address)?;
            Ok(Client {
                address: client.address,
                class: client.class,
                title: client.title,
                pid: client.pid,
            })
        })
        .collect()
}

pub fn layers() -> Result<Vec<Layer>, String> {
    let outputs: HashMap<String, RawLayers> = query("j/layers")?;
    outputs
        .into_values()
        .flat_map(|output| output.levels.into_values())
        .flatten()
        .map(|layer| {
            check_address(&layer.address)?;
            Ok(Layer {
                namespace: layer.namespace,
                pid: layer.pid,
            })
        })
        .collect()
}

pub fn exit() -> Result<(), String> {
    const EXIT: &str = "/dispatch hl.dsp.exit()";
    let reply =
        hyprctl::request(EXIT).map_err(|error| format!("cannot ask Hyprland {EXIT}: {error}"))?;
    if reply.trim() != "ok" {
        return Err(format!("Hyprland refused {EXIT}: {}", reply.trim()));
    }
    Ok(())
}

pub fn window_changes() -> Result<UnixStream, String> {
    hyprctl::events().map_err(|error| format!("cannot hear Hyprland's events: {error}"))
}

pub fn parse_lock(lock: &str) -> Result<i32, String> {
    let mut lines = lock.lines();
    let pid = lines
        .next()
        .and_then(|line| line.parse::<i32>().ok())
        .filter(|pid| *pid > 1)
        .ok_or("hyprland.lock names no process")?;
    if lines.next().is_none_or(str::is_empty) || lines.any(|line| !line.is_empty()) {
        return Err("hyprland.lock holds more than it should".to_owned());
    }
    Ok(pid)
}

/// Hyprland's windows are named by a nonzero number in hex, which goes into a dispatcher as is.
pub fn check_address(address: &str) -> Result<(), String> {
    let valid = address.strip_prefix("0x").is_some_and(|hex| {
        !hex.is_empty()
            && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
            && u64::from_str_radix(hex, 16).is_ok_and(|value| value > 0)
    });
    if valid {
        Ok(())
    } else {
        Err(format!("Hyprland named a window {address:?}"))
    }
}

#[cfg(test)]
#[path = "hyprland_session_test.rs"]
mod tests;
