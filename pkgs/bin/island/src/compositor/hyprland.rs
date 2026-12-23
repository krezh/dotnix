use std::{
    collections::{BTreeSet, HashMap},
    io::{self, BufRead, BufReader},
    os::unix::net::UnixStream,
    time::Duration,
};

use serde::Deserialize;
use tracing::{info, trace, warn};

use super::{
    Compositor,
    hyprctl::{self, dispatch, lua_string, query},
    hyprland_binds, hyprland_session, windows,
};
use crate::{
    features::Feed,
    profile,
    supervisor::Ended,
    wm::{Client, Keybind, Layer, Monitor, Place, Snapshot, Special, Window, Workspace},
};

const READ_AGAIN: Duration = Duration::from_millis(500);

#[derive(Deserialize)]
struct RawMonitor {
    #[serde(default)]
    id: i64,
    name: String,
    focused: bool,
    #[serde(rename = "activeWorkspace")]
    active_workspace: RawWorkspaceRef,
    /// Named `special:…` while one shows over the active workspace.
    #[serde(rename = "specialWorkspace", default)]
    special_workspace: Option<RawWorkspaceRef>,
    x: i32,
    y: i32,
    width: f32,
    height: f32,
    scale: f32,
    /// wl_output transform: odd values rotate by 90° or 270°.
    #[serde(default)]
    transform: u8,
}

impl RawMonitor {
    fn logical_size(&self) -> (i32, i32) {
        let (width, height) = if self.transform % 2 == 1 {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        };
        let scale = self.scale.max(0.1);
        (
            (width / scale).round() as i32,
            (height / scale).round() as i32,
        )
    }
}

#[derive(Deserialize)]
struct RawWorkspaceRef {
    /// Only a numbered workspace has one.
    #[serde(default)]
    id: Option<i64>,
    #[serde(default)]
    name: String,
}

impl RawWorkspaceRef {
    fn special(&self) -> Option<String> {
        special_name(&self.name)
    }
}

/// A special workspace's name from Hyprland's `special:…`, the unnamed one as `special`.
fn special_name(name: &str) -> Option<String> {
    let name = name.strip_prefix("special:")?;
    Some(if name.is_empty() { "special" } else { name }.to_owned())
}

#[derive(Deserialize)]
struct RawWorkspace {
    #[serde(default)]
    id: Option<i64>,
    #[serde(default)]
    name: String,
    monitor: String,
    windows: u32,
    #[serde(default)]
    hasfullscreen: bool,
}

#[derive(Deserialize)]
struct RawClient {
    address: String,
    workspace: RawWorkspaceRef,
    /// Fullscreen mode bits: 1 is maximized, 2 is real fullscreen.
    #[serde(default)]
    fullscreen: u8,
    #[serde(default)]
    class: String,
    #[serde(default)]
    title: String,
    /// The monitor's id.
    #[serde(default)]
    monitor: i64,
    #[serde(default)]
    at: [i32; 2],
    #[serde(default)]
    size: [i32; 2],
    #[serde(default)]
    floating: bool,
    #[serde(default = "mapped")]
    mapped: bool,
    #[serde(default)]
    hidden: bool,
    #[serde(rename = "stableId", default)]
    stable_id: String,
    /// 0 for the window focused last, counting back.
    #[serde(rename = "focusHistoryID", default)]
    focus_history: i64,
}

fn mapped() -> bool {
    true
}

fn bare(address: &str) -> &str {
    address.trim_start_matches("0x")
}

fn window(address: &str) -> String {
    lua_string(&format!("address:0x{}", bare(address)))
}

/// Hyprland's windows, most recently focused first, none of them urgent yet.
fn windows_of(clients: &[RawClient], monitors: &[RawMonitor]) -> Vec<Window> {
    let mut clients: Vec<&RawClient> = clients
        .iter()
        .filter(|client| client.mapped && !client.hidden)
        .collect();
    clients.sort_by_key(|client| client.focus_history);
    clients
        .into_iter()
        .filter_map(|client| {
            let place = match client.workspace.special() {
                Some(name) => Place::Special(name),
                None => Place::Workspace {
                    id: client.workspace.id.filter(|id| *id > 0)?.to_string(),
                    name: client.workspace.name.clone(),
                },
            };
            let monitor = monitors
                .iter()
                .find(|monitor| monitor.id == client.monitor)?;
            Some(Window {
                urgent: false,
                address: client.address.clone(),
                id: client.stable_id.clone(),
                class: client.class.clone(),
                title: client.title.clone(),
                place,
                monitor: monitor.name.clone(),
                x: client.at[0] - monitor.x,
                y: client.at[1] - monitor.y,
                width: client.size[0],
                height: client.size[1],
                floating: client.floating,
            })
        })
        .collect()
}

/// One output's layer surfaces, keyed by layer ("0" background … "3" overlay).
#[derive(Deserialize)]
struct RawLayers {
    levels: HashMap<String, Vec<RawLayer>>,
}

#[derive(Deserialize)]
struct RawLayer {
    x: i32,
    y: i32,
    namespace: String,
    pid: u32,
}

/// What [`Follower::urgent_places`] holds for a special workspace with an urgent window.
fn urgent_special(name: &str) -> String {
    format!("special:{name}")
}

/// Every special workspace holding windows or `shown` on some monitor, by name; `open` is the one
/// over this monitor.
fn specials_of(
    workspaces: &[RawWorkspace],
    shown: &[String],
    open: Option<&str>,
    urgent: &BTreeSet<String>,
) -> Vec<Special> {
    let mut names: Vec<String> = workspaces
        .iter()
        .filter(|workspace| workspace.windows > 0)
        .filter_map(|workspace| special_name(&workspace.name))
        .chain(shown.iter().cloned())
        .collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .map(|name| Special {
            urgent: urgent.contains(&urgent_special(&name)),
            open: open == Some(name.as_str()),
            name,
        })
        .collect()
}

/// `clients` when already read, so they are not asked for twice.
fn snapshot(
    urgent: &BTreeSet<String>,
    raw_monitors: Vec<RawMonitor>,
    clients: Option<&[RawClient]>,
) -> io::Result<Snapshot> {
    let raw_workspaces: Vec<RawWorkspace> = query("j/workspaces")?;
    // `hasfullscreen` is also set for maximized windows, which leave the bar visible.
    let fullscreen: BTreeSet<i64> = if raw_workspaces
        .iter()
        .any(|workspace| workspace.hasfullscreen)
    {
        let queried;
        let clients = match clients {
            Some(clients) => clients,
            None => {
                queried = query::<Vec<RawClient>>("j/clients")?;
                &queried
            }
        };
        clients
            .iter()
            .filter(|client| client.fullscreen & 2 != 0)
            .filter_map(|client| client.workspace.id)
            .collect()
    } else {
        BTreeSet::new()
    };
    let shown: Vec<String> = raw_monitors
        .iter()
        .filter_map(|monitor| monitor.special_workspace.as_ref()?.special())
        .collect();
    let monitors = raw_monitors
        .into_iter()
        .map(|monitor| {
            let open = monitor
                .special_workspace
                .as_ref()
                .and_then(RawWorkspaceRef::special);
            let specials = specials_of(&raw_workspaces, &shown, open.as_deref(), urgent);
            let mut workspaces: Vec<(i64, &RawWorkspace)> = raw_workspaces
                .iter()
                .filter(|workspace| workspace.monitor == monitor.name)
                .filter_map(|workspace| Some((workspace.id.filter(|id| *id > 0)?, workspace)))
                .collect();
            workspaces.sort_by_key(|(id, _)| *id);
            let workspaces = workspaces
                .into_iter()
                .map(|(id, workspace)| {
                    let id = id.to_string();
                    Workspace {
                        occupied: workspace.windows > 0,
                        urgent: urgent.contains(&id),
                        id,
                    }
                })
                .collect();
            let active = monitor.active_workspace.id;
            let (width, height) = monitor.logical_size();
            Monitor {
                fullscreen: active.is_some_and(|active| fullscreen.contains(&active)),
                active: active.map(|active| active.to_string()),
                x: monitor.x,
                y: monitor.y,
                width,
                height,
                name: monitor.name,
                focused: monitor.focused,
                workspaces,
                specials,
            }
        })
        .collect();
    Ok(Snapshot { monitors })
}

/// Events after which the windows are read again: they come, go or move.
fn moves_windows(event: &str) -> bool {
    const EVENTS: [&str; 12] = [
        "openwindow",
        "closewindow",
        "movewindowv2",
        "changefloatingmode",
        "pin",
        "moveintogroup",
        "moveoutofgroup",
        "moveworkspacev2",
        "renameworkspace",
        "changeworkspaceid",
        "monitoraddedv2",
        "monitorremovedv2",
    ];
    EVENTS.contains(&event)
}

fn affects_workspaces(event: &str) -> bool {
    const EVENTS: [&str; 17] = [
        "fullscreen",
        "activespecial",
        "activespecialv2",
        "workspace",
        "workspacev2",
        "focusedmon",
        "focusedmonv2",
        "createworkspacev2",
        "destroyworkspacev2",
        "moveworkspacev2",
        "renameworkspace",
        "changeworkspaceid",
        "monitoraddedv2",
        "monitorremovedv2",
        "openwindow",
        "closewindow",
        "movewindowv2",
    ];
    EVENTS.contains(&event)
}

/// What the events read so far ask for, done once those already waiting are in too.
#[derive(Clone, Copy, Default)]
struct Wanted {
    share: bool,
    windows: bool,
    workspaces: bool,
}

/// What following Hyprland's events keeps: the windows, which ask for attention, and the
/// workspaces last published.
struct Follower<'a> {
    feed: &'a Feed<Snapshot>,
    windows: Vec<Window>,
    /// Addresses without `0x`: a window stays urgent until it is focused or its workspace shown.
    urgent: BTreeSet<String>,
    last: Snapshot,
}

impl Follower<'_> {
    fn knows(&self, address: &str) -> Option<usize> {
        self.windows
            .iter()
            .position(|window| bare(&window.address) == address)
    }

    fn share_windows(&mut self) {
        for window in &mut self.windows {
            window.urgent = self.urgent.contains(bare(&window.address));
        }
        windows::set(&self.windows);
    }

    /// Workspace ids and [`urgent_special`] names with an urgent window.
    fn urgent_places(&self) -> BTreeSet<String> {
        self.windows
            .iter()
            .filter(|window| self.urgent.contains(bare(&window.address)))
            .map(|window| match &window.place {
                Place::Workspace { id, .. } => id.clone(),
                Place::Special(name) => urgent_special(name),
            })
            .collect()
    }

    /// Reads what `wanted` asks for, each thing once, leaving in it what could not be read; whether
    /// the workspaces are still wanted.
    fn catch_up(&mut self, unread: &mut Wanted) -> bool {
        let wanted = std::mem::take(unread);
        let read = wanted.windows || wanted.workspaces;
        let monitors = if read {
            match query::<Vec<RawMonitor>>("j/monitors") {
                Ok(monitors) => Some(monitors),
                Err(error) => {
                    warn!("cannot read the monitors: {error}");
                    None
                }
            }
        } else {
            None
        };
        let clients = match &monitors {
            Some(monitors) if wanted.windows => match query::<Vec<RawClient>>("j/clients") {
                Ok(clients) => {
                    self.windows = windows_of(&clients, monitors);
                    Some(clients)
                }
                Err(error) => {
                    warn!("cannot read the windows: {error}");
                    None
                }
            },
            _ => None,
        };
        if wanted.share || read {
            self.share_windows();
        }
        unread.windows = wanted.windows && clients.is_none();
        unread.workspaces = wanted.workspaces && monitors.is_none();
        match monitors {
            Some(monitors) if wanted.workspaces => {
                match snapshot(&self.urgent_places(), monitors, clients.as_deref()) {
                    Ok(current) => self.publish(current),
                    Err(error) => {
                        warn!("cannot read the workspaces: {error}");
                        unread.workspaces = true;
                        true
                    }
                }
            }
            _ => true,
        }
    }

    /// Publishes the workspaces if they changed; whether they are still wanted.
    fn publish(&mut self, mut current: Snapshot) -> bool {
        let shown: Vec<&str> = current
            .monitors
            .iter()
            .filter_map(|monitor| monitor.active.as_deref())
            .collect();
        let open: Vec<&str> = current
            .monitors
            .iter()
            .flat_map(|monitor| &monitor.specials)
            .filter(|special| special.open)
            .map(|special| special.name.as_str())
            .collect();
        let windows = &self.windows;
        let seen = |address: &String| {
            windows.iter().any(|window| {
                bare(&window.address) == address
                    && match &window.place {
                        Place::Workspace { id, .. } => shown.contains(&id.as_str()),
                        Place::Special(name) => open.contains(&name.as_str()),
                    }
            })
        };
        let before = self.urgent.len();
        self.urgent.retain(|address| !seen(address));
        if self.urgent.len() != before {
            self.share_windows();
            let urgent = self.urgent_places();
            for monitor in &mut current.monitors {
                for workspace in &mut monitor.workspaces {
                    workspace.urgent = urgent.contains(&workspace.id);
                }
                for special in &mut monitor.specials {
                    special.urgent = urgent.contains(&urgent_special(&special.name));
                }
            }
        }
        if current == self.last {
            return true;
        }
        trace!(snapshot = ?current, "workspaces changed");
        self.last = current.clone();
        self.feed.publish(current)
    }

    /// Takes in one event, adding to what is `wanted`.
    fn event(&mut self, event: &str, data: &str, wanted: &mut Wanted) {
        let mut workspaces = affects_workspaces(event);
        match event {
            "activewindowv2" if !data.is_empty() => {
                workspaces |= self.urgent.remove(bare(data));
                match self.knows(data) {
                    Some(at) => self.windows[..=at].rotate_right(1),
                    None => wanted.windows = true,
                }
            }
            "windowtitlev2" => {
                let (address, title) = data.split_once(',').unwrap_or((data, ""));
                match self.knows(address) {
                    Some(at) => title.clone_into(&mut self.windows[at].title),
                    None => wanted.windows = true,
                }
            }
            "urgent" => {
                self.urgent.insert(bare(data).to_owned());
                if self.knows(bare(data)).is_none() {
                    wanted.windows = true;
                }
                workspaces = true;
            }
            _ if moves_windows(event) => {
                if event == "closewindow" {
                    self.urgent.remove(bare(data));
                }
                wanted.windows = true;
            }
            _ if !workspaces => return,
            _ => {}
        }
        wanted.share = true;
        wanted.workspaces |= workspaces;
    }
}

fn follow(events: UnixStream, feed: &Feed<Snapshot>) -> Ended {
    let mut follower = Follower {
        feed,
        windows: Vec::new(),
        urgent: BTreeSet::new(),
        last: Snapshot::default(),
    };
    let mut wanted = Wanted {
        share: true,
        windows: true,
        workspaces: true,
    };
    if !follower.catch_up(&mut wanted) {
        return Ended::Unwanted;
    }
    info!("following Hyprland's events");
    let mut events = BufReader::new(events);
    let mut line = Vec::new();
    loop {
        let again = (wanted.windows || wanted.workspaces).then_some(READ_AGAIN);
        if let Err(error) = events.get_ref().set_read_timeout(again) {
            return Ended::Failed(error.to_string());
        }
        match events.read_until(b'\n', &mut line) {
            Ok(0) => return Ended::Failed("the event socket closed".to_owned()),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if !follower.catch_up(&mut wanted) {
                    return Ended::Unwanted;
                }
                continue;
            }
            Err(error) => return Ended::Failed(error.to_string()),
        }
        // Window titles in the stream can be any bytes.
        let text = String::from_utf8_lossy(line.strip_suffix(b"\n").unwrap_or(&line));
        let (event, data) = text.split_once(">>").unwrap_or((&text, ""));
        follower.event(event, data, &mut wanted);
        line.clear();
        // A burst, such as the several events of one workspace switch, is read in once it is all in.
        if events.buffer().is_empty() && !follower.catch_up(&mut wanted) {
            return Ended::Unwanted;
        }
    }
}

pub struct Hyprland;

impl Compositor for Hyprland {
    const NAME: &'static str = "hyprland";

    fn detect() -> bool {
        hyprctl::socket_dir().is_ok_and(|dir| dir.join(".socket.sock").exists())
    }

    fn start(feed: Feed<Snapshot>) -> Option<Self> {
        let mut events = Some(hyprctl::events().ok()?);
        feed.supervise(
            move |feed| match events.take().map_or_else(hyprctl::events, Ok) {
                Ok(events) => follow(events, feed),
                Err(error) => Ended::Failed(error.to_string()),
            },
        );
        Some(Self)
    }

    fn focus_relative(&self, step: i32) {
        let target = format!("m{step:+}");
        if let Err(error) = dispatch(&format!(
            "hl.dsp.focus({{workspace = {}}})",
            lua_string(&target)
        )) {
            warn!(step, "cannot switch workspace: {error}");
        }
    }

    fn focus_window(&self, address: &str) {
        if let Err(error) = dispatch(&format!("hl.dsp.focus({{window = {}}})", window(address))) {
            warn!(window = address, "cannot focus the window: {error}");
        }
    }

    fn close_window(&self, address: &str) -> Result<(), String> {
        hyprland_session::check_address(address)?;
        dispatch(&format!(
            "hl.dsp.window.close({{window = {}}})",
            window(address)
        ))
        .map_err(|error| format!("cannot close window {address}: {error}"))
    }

    fn top_gap(&self) -> Option<f32> {
        let option: serde_json::Value = query("j/getoption general:gaps_out").ok()?;
        option["css"]
            .as_str()
            .and_then(|css| css.split_whitespace().next())
            .and_then(|top| top.parse().ok())
            .or_else(|| option["int"].as_f64().map(|value| value as f32))
    }

    fn focused_class(&self) -> Option<String> {
        let window: serde_json::Value = query("j/activewindow").ok()?;
        window["class"]
            .as_str()
            .filter(|class| !class.is_empty())
            .map(str::to_owned)
    }

    fn focused_monitor(&self) -> Option<String> {
        let monitors: Vec<RawMonitor> = query("j/monitors").ok()?;
        monitors
            .into_iter()
            .find(|monitor| monitor.focused)
            .map(|monitor| monitor.name)
    }

    fn surface_origin(&self, monitor: &str) -> Option<(i32, i32)> {
        let mut outputs: HashMap<String, RawLayers> = query("j/layers").ok()?;
        let pid = std::process::id();
        outputs
            .remove(monitor)?
            .levels
            .into_values()
            .flatten()
            .find(|layer| layer.namespace == profile::namespace() && layer.pid == pid)
            .map(|layer| (layer.x, layer.y))
    }

    fn process(&self) -> Result<i32, String> {
        hyprland_session::process()
    }

    fn clients(&self) -> Result<Vec<Client>, String> {
        hyprland_session::clients()
    }

    fn layers(&self) -> Result<Vec<Layer>, String> {
        hyprland_session::layers()
    }

    fn exit(&self) -> Result<(), String> {
        hyprland_session::exit()
    }

    fn window_changes(&self) -> Result<UnixStream, String> {
        hyprland_session::window_changes()
    }

    fn keybinds(&self) -> Result<Vec<Keybind>, String> {
        hyprland_binds::keybinds()
    }

    fn run_keybind(&self, run: &str) -> Result<(), String> {
        hyprland_binds::run(run)
    }

    fn power_screens(&self, on: bool) -> Result<(), String> {
        let state = if on { "on" } else { "off" };
        dispatch(&format!("hl.dsp.dpms({{ action = \"{state}\" }})"))
            .map_err(|error| format!("cannot turn the screens {state}: {error}"))
    }
}

#[cfg(test)]
#[path = "hyprland_test.rs"]
mod tests;
