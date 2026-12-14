//! Hyprland's keybinds, from its `binds` request, each run again by handing its Lua function to
//! `hl.dispatch`.

use serde::Deserialize;

use super::hyprctl::{dispatch, query};
use crate::wm::{Held, Keybind};

const SHIFT: u32 = 1;
const CTRL: u32 = 4;
const ALT: u32 = 8;
const SUPER: u32 = 64;
/// The key left of 1, which a config often names by its code.
const GRAVE_CODE: u32 = 49;

#[derive(Deserialize)]
pub(super) struct RawBind {
    #[serde(default)]
    locked: bool,
    #[serde(default)]
    repeat: bool,
    #[serde(default)]
    modmask: u32,
    #[serde(default)]
    submap: String,
    #[serde(default)]
    key: String,
    #[serde(default)]
    keycode: u32,
    #[serde(default)]
    catch_all: bool,
    #[serde(default)]
    description: String,
    #[serde(default)]
    dispatcher: String,
    #[serde(default)]
    arg: String,
}

pub fn keybinds() -> Result<Vec<Keybind>, String> {
    let raw: Vec<RawBind> =
        query("j/binds").map_err(|error| format!("cannot read Hyprland's keybinds: {error}"))?;
    Ok(raw.into_iter().filter_map(keybind).collect())
}

pub(super) fn keybind(raw: RawBind) -> Option<Keybind> {
    if raw.catch_all {
        return None;
    }
    let key = if !raw.key.is_empty() {
        raw.key
    } else if raw.keycode == GRAVE_CODE {
        "Grave".to_owned()
    } else if raw.keycode != 0 {
        format!("code:{}", raw.keycode)
    } else {
        return None;
    };
    let held = [
        (SUPER, Held::Super),
        (CTRL, Held::Ctrl),
        (ALT, Held::Alt),
        (SHIFT, Held::Shift),
    ]
    .into_iter()
    .filter(|(bit, _)| raw.modmask & bit != 0)
    .map(|(_, held)| held)
    .collect();
    let action = dispatcher_name(&raw.dispatcher);
    Some(Keybind {
        held,
        key,
        submap: Some(raw.submap).filter(|submap| !submap.is_empty()),
        name: Some(raw.description).filter(|name| !name.is_empty()),
        about: None,
        group: group(&action).map(str::to_owned),
        command: None,
        locked: raw.locked,
        repeats: raw.repeat,
        run: raw.arg,
        action,
    })
}

/// `HL.Dispatcher(exec_cmd)` as `exec_cmd`; a plain Lua function as `lua`.
pub(super) fn dispatcher_name(dispatcher: &str) -> String {
    dispatcher
        .strip_prefix("HL.Dispatcher(")
        .and_then(|rest| rest.strip_suffix(')'))
        .map_or_else(
            || {
                if dispatcher.starts_with("function") {
                    "lua".to_owned()
                } else {
                    dispatcher.to_owned()
                }
            },
            str::to_owned,
        )
}

/// Where umbriel would list an action like it, so both compositors group the same way.
fn group(dispatcher: &str) -> Option<&'static str> {
    Some(match dispatcher {
        "exec_cmd" | "exec_raw" => "Apps",
        "focus" | "cycle_next" | "bring_to_top" => "Focus",
        "move" | "move_window" | "swap" | "move_to_corner" | "center" | "resize" | "drag"
        | "swap_monitors" => "Move & size",
        "close" | "kill" | "float" | "fullscreen" | "fullscreen_state" | "pseudo" | "pin"
        | "layout" | "toggle_swallow" | "alter_zorder" | "signal" | "tag" | "clear_tags"
        | "set_prop" | "deny_from_group" | "lock" | "lock_active" | "toggle" | "next" | "prev"
        | "active" => "Windows",
        "toggle_special" | "rename" | "change_id" => "Workspaces",
        "exit"
        | "reload_config"
        | "dpms"
        | "submap"
        | "pass"
        | "send_shortcut"
        | "send_key_state"
        | "global"
        | "event"
        | "force_renderer_reload"
        | "force_idle"
        | "release_input_capture" => "System",
        _ => return None,
    })
}

/// `run` is the registry reference Hyprland keeps the keybind's Lua function under.
pub fn run(run: &str) -> Result<(), String> {
    if run.is_empty() || !run.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("cannot run this keybind: Hyprland gave no reference to it".to_owned());
    }
    dispatch(&format!("debug.getregistry()[{run}]"))
        .map_err(|error| format!("cannot run the keybind: {error}"))
}

#[cfg(test)]
#[path = "hyprland_binds_test.rs"]
mod tests;
