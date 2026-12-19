//! umbriel, followed through its event stream, where each event is the whole of one family:
//! outputs, workspaces or windows.

use std::os::unix::net::UnixStream;

use serde::Deserialize;
use serde_json::{Value, json};
use tracing::{info, trace, warn};

use super::{
    Compositor, umbriel_binds,
    umbriel_ipc::{self, Event, Events, action, query},
    umbriel_session, windows,
};
use crate::{
    features::Feed,
    profile,
    supervisor::Ended,
    wm::{Client, Keybind, Layer, Monitor, Place, Snapshot, Special, Window, Workspace},
};

const FAMILIES: [&str; 3] = ["outputs", "workspaces", "windows"];

#[derive(Clone, Copy, Default, Deserialize)]
struct Position {
    x: i32,
    y: i32,
}

#[derive(Clone, Copy, Default, Deserialize)]
struct Size {
    width: i32,
    height: i32,
}

#[derive(Deserialize)]
struct RawOutput {
    name: String,
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    focused: bool,
    /// A workspace's id, or empty.
    #[serde(default)]
    active_workspace: String,
    #[serde(default)]
    position: Position,
    /// Logical, after scaling and rotation.
    #[serde(default)]
    logical_size: Size,
}

#[derive(Deserialize)]
struct RawWorkspace {
    id: String,
    #[serde(default)]
    name: String,
    /// From 1 on its output; none while it has no output.
    #[serde(default)]
    index: Option<u32>,
    #[serde(default)]
    output: Option<String>,
    #[serde(default)]
    occupied: bool,
    #[serde(default)]
    urgent: bool,
}

#[derive(Deserialize)]
struct RawWindow {
    id: String,
    /// A workspace's id, or empty in a scratchpad.
    #[serde(default)]
    workspace: String,
    #[serde(default)]
    scratchpad: String,
    /// Holds the seat's focus.
    #[serde(default)]
    active: bool,
    #[serde(default)]
    app_id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    output: String,
    #[serde(default)]
    floating: bool,
    #[serde(default)]
    fullscreen: bool,
    #[serde(default)]
    visible: bool,
    #[serde(default)]
    tab_hidden: bool,
    #[serde(default)]
    urgent: bool,
    /// Layout coordinates.
    #[serde(default)]
    x: i32,
    #[serde(default)]
    y: i32,
    #[serde(default)]
    w: i32,
    #[serde(default)]
    h: i32,
}

#[derive(Deserialize)]
struct RawLayer {
    #[serde(default)]
    namespace: String,
    #[serde(default)]
    output: String,
    #[serde(default)]
    mapped: bool,
    #[serde(default)]
    pid: i64,
    #[serde(default)]
    x: i32,
    #[serde(default)]
    y: i32,
}

/// The newest snapshot of each family, once each has come.
#[derive(Default)]
struct Desktop {
    outputs: Option<Vec<RawOutput>>,
    workspaces: Option<Vec<RawWorkspace>>,
    windows: Option<Vec<RawWindow>>,
}

/// Each scratchpad holding windows, by name; open where one of its windows shows on `output`.
/// umbriel does not report a scratchpad shown with no windows in it.
fn specials_of(windows: &[RawWindow], output: &str) -> Vec<Special> {
    let mut specials: Vec<Special> = Vec::new();
    for window in windows
        .iter()
        .filter(|window| !window.scratchpad.is_empty())
    {
        let at = match specials
            .iter()
            .position(|special| special.name == window.scratchpad)
        {
            Some(at) => at,
            None => {
                specials.push(Special {
                    name: window.scratchpad.clone(),
                    urgent: false,
                    open: false,
                });
                specials.len() - 1
            }
        };
        specials[at].urgent |= window.urgent;
        specials[at].open |= window.visible && window.output == output;
    }
    specials.sort_by(|a, b| a.name.cmp(&b.name));
    specials
}

fn snapshot(outputs: &[RawOutput], workspaces: &[RawWorkspace], windows: &[RawWindow]) -> Snapshot {
    let monitors = outputs
        .iter()
        .filter(|output| output.enabled)
        .map(|output| {
            let mut own: Vec<&RawWorkspace> = workspaces
                .iter()
                .filter(|workspace| workspace.output.as_deref() == Some(output.name.as_str()))
                .collect();
            own.sort_by_key(|workspace| workspace.index);
            let active =
                (!output.active_workspace.is_empty()).then(|| output.active_workspace.clone());
            let fullscreen = windows.iter().any(|window| {
                window.fullscreen
                    && window.visible
                    && window.output == output.name
                    && active.as_deref() == Some(window.workspace.as_str())
            });
            Monitor {
                name: output.name.clone(),
                x: output.position.x,
                y: output.position.y,
                width: output.logical_size.width,
                height: output.logical_size.height,
                focused: output.focused,
                active,
                fullscreen,
                workspaces: own
                    .into_iter()
                    .map(|workspace| Workspace {
                        id: workspace.id.clone(),
                        occupied: workspace.occupied,
                        urgent: workspace.urgent,
                    })
                    .collect(),
                specials: specials_of(windows, &output.name),
            }
        })
        .collect();
    Snapshot { monitors }
}

/// Moves the focused window to the front of `order`, the ids most recently focused first, and
/// keeps only the windows still there; a new window goes last until it is focused.
fn refocus(order: &mut Vec<String>, windows: &[RawWindow]) {
    order.retain(|id| windows.iter().any(|window| &window.id == id));
    for window in windows {
        if !order.contains(&window.id) {
            order.push(window.id.clone());
        }
    }
    if let Some(focused) = windows.iter().find(|window| window.active)
        && let Some(at) = order.iter().position(|id| id == &focused.id)
    {
        order[..=at].rotate_right(1);
    }
}

/// umbriel's windows in `order`, placed relative to their output.
fn windows_of(
    outputs: &[RawOutput],
    workspaces: &[RawWorkspace],
    windows: &[RawWindow],
    order: &[String],
) -> Vec<Window> {
    let mut listed: Vec<Window> = windows
        .iter()
        .filter(|window| !window.tab_hidden)
        .filter_map(|window| {
            let place = if !window.scratchpad.is_empty() {
                Place::Special(window.scratchpad.clone())
            } else if !window.workspace.is_empty() {
                let name = workspaces
                    .iter()
                    .find(|workspace| workspace.id == window.workspace)
                    .map_or_else(
                        || window.workspace.clone(),
                        |workspace| workspace.name.clone(),
                    );
                Place::Workspace {
                    id: window.workspace.clone(),
                    name,
                }
            } else {
                return None;
            };
            let output = outputs.iter().find(|output| output.name == window.output)?;
            Some(Window {
                address: window.id.clone(),
                id: window.id.clone(),
                class: window.app_id.clone(),
                title: window.title.clone(),
                place,
                monitor: output.name.clone(),
                x: window.x - output.position.x,
                y: window.y - output.position.y,
                width: window.w,
                height: window.h,
                floating: window.floating,
                urgent: window.urgent,
            })
        })
        .collect();
    listed.sort_by_key(|window| order.iter().position(|id| id == &window.id));
    listed
}

struct Follower<'a> {
    feed: &'a Feed<Snapshot>,
    desktop: Desktop,
    order: Vec<String>,
    windows: Vec<Window>,
    last: Snapshot,
}

impl Follower<'_> {
    fn take(&mut self, Event { event, data }: Event) {
        let read = match event.as_str() {
            "outputs" => {
                serde_json::from_value(data).map(|outputs| self.desktop.outputs = Some(outputs))
            }
            "workspaces" => serde_json::from_value(data)
                .map(|workspaces| self.desktop.workspaces = Some(workspaces)),
            "windows" => serde_json::from_value(data).map(|windows: Vec<RawWindow>| {
                refocus(&mut self.order, &windows);
                self.desktop.windows = Some(windows);
            }),
            _ => return,
        };
        if let Err(error) = read {
            warn!("cannot read umbriel's {event}: {error}");
        }
    }

    /// Shares what changed once every family has come; whether the workspaces are still wanted.
    fn publish(&mut self) -> bool {
        let Desktop {
            outputs: Some(outputs),
            workspaces: Some(workspaces),
            windows: Some(raw),
        } = &self.desktop
        else {
            return true;
        };
        let windows = windows_of(outputs, workspaces, raw, &self.order);
        if windows != self.windows {
            windows::set(&windows);
            self.windows = windows;
        }
        let current = snapshot(outputs, workspaces, raw);
        if current == self.last {
            return true;
        }
        trace!(snapshot = ?current, "workspaces changed");
        self.last = current.clone();
        self.feed.publish(current)
    }
}

fn follow(mut events: Events, feed: &Feed<Snapshot>) -> Ended {
    let mut follower = Follower {
        feed,
        desktop: Desktop::default(),
        order: Vec::new(),
        windows: Vec::new(),
        last: Snapshot::default(),
    };
    info!("following umbriel's events");
    loop {
        match events.next() {
            Ok(event) => follower.take(event),
            Err(error) => return Ended::Failed(error.to_string()),
        }
        // A burst, such as the first snapshot of every family, is shared once it is all in.
        if !events.pending() && !follower.publish() {
            return Ended::Unwanted;
        }
    }
}

pub struct Umbriel;

impl Compositor for Umbriel {
    const NAME: &'static str = "umbriel";

    fn detect() -> bool {
        umbriel_ipc::socket().is_some_and(|socket| socket.exists())
    }

    fn start(feed: Feed<Snapshot>) -> Option<Self> {
        let mut events = Some(Events::subscribe(&FAMILIES).ok()?);
        feed.supervise(move |feed| {
            match events
                .take()
                .map_or_else(|| Events::subscribe(&FAMILIES), Ok)
            {
                Ok(events) => follow(events, feed),
                Err(error) => Ended::Failed(error.to_string()),
            }
        });
        Some(Self)
    }

    fn focus_relative(&self, step: i32) {
        let name = if step > 0 {
            "workspace-next"
        } else {
            "workspace-previous"
        };
        for _ in 0..step.unsigned_abs() {
            if let Err(error) = action(name, json!({})) {
                warn!(step, "cannot switch workspace: {error}");
                return;
            }
        }
    }

    fn focus_window(&self, address: &str) {
        if let Err(error) = action("window-focus", json!({ "window": address })) {
            warn!(window = address, "cannot focus the window: {error}");
        }
    }

    fn close_window(&self, address: &str) -> Result<(), String> {
        action("window-close", json!({ "window": address }))
            .map_err(|error| format!("cannot close window {address}: {error}"))
    }

    fn top_gap(&self) -> Option<f32> {
        umbriel_ipc::config("layout.gap")
            .ok()?
            .as_f64()
            .map(|gap| gap as f32)
    }

    fn focused_class(&self) -> Option<String> {
        let window: Value = query("focused-window").ok()?;
        window["app_id"]
            .as_str()
            .filter(|class| !class.is_empty())
            .map(str::to_owned)
    }

    fn focused_monitor(&self) -> Option<String> {
        let outputs: Vec<RawOutput> = query("outputs").ok()?;
        outputs
            .into_iter()
            .find(|output| output.focused)
            .map(|output| output.name)
    }

    fn surface_origin(&self, monitor: &str) -> Option<(i32, i32)> {
        let layers: Vec<RawLayer> = query("layers").ok()?;
        let pid = i64::from(std::process::id());
        layers
            .into_iter()
            .find(|layer| {
                layer.mapped
                    && layer.output == monitor
                    && layer.namespace == profile::namespace()
                    && layer.pid == pid
            })
            .map(|layer| (layer.x, layer.y))
    }

    fn process(&self) -> Result<i32, String> {
        umbriel_session::process()
    }

    fn clients(&self) -> Result<Vec<Client>, String> {
        umbriel_session::clients()
    }

    fn layers(&self) -> Result<Vec<Layer>, String> {
        umbriel_session::layers()
    }

    fn exit(&self) -> Result<(), String> {
        umbriel_session::exit()
    }

    fn window_changes(&self) -> Result<UnixStream, String> {
        umbriel_session::window_changes()
    }

    fn keybinds(&self) -> Result<Vec<Keybind>, String> {
        umbriel_binds::keybinds()
    }

    fn run_keybind(&self, run: &str) -> Result<(), String> {
        umbriel_binds::run(run)
    }

    fn power_screens(&self, on: bool) -> Result<(), String> {
        let name = if on { "dpms-on" } else { "dpms-off" };
        action(name, json!({})).map_err(|error| format!("cannot run {name}: {error}"))
    }
}

#[cfg(test)]
#[path = "umbriel_test.rs"]
mod tests;
