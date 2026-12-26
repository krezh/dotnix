//! What a compositor provides, [`Compositor`], and the one island runs on, reached through
//! [`backend`].

use std::{
    os::unix::net::UnixStream,
    sync::{Arc, OnceLock},
};

use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use tracing::{info, warn};

use crate::{
    features::Feed,
    wm::{Client, Keybind, Layer, Snapshot},
};

pub trait Compositor: Send + Sync + Sized + 'static {
    const NAME: &'static str;
    const DISPLAY_NAME: &'static str = Self::NAME;

    fn detect() -> bool;

    /// Publishes a [`Snapshot`] on every change; `None` when it cannot connect.
    fn start(feed: Feed<Snapshot>) -> Option<Self>;

    fn focus_relative(&self, step: i32);

    /// `address` is a [`Window`](crate::wm::Window)'s.
    fn focus_window(&self, _address: &str) {}

    fn close_window(&self, _address: &str) -> Result<(), String> {
        Err(format!("{} cannot close windows", Self::NAME))
    }

    /// So the island lines up with windows.
    fn top_gap(&self) -> Option<f32> {
        None
    }

    fn focused_class(&self) -> Option<String> {
        None
    }

    /// The focused monitor's name, such as `DP-1`.
    fn focused_monitor(&self) -> Option<String> {
        None
    }

    /// Where this process's island surface on `monitor` sits on the desktop, in logical pixels.
    /// Another bar's exclusive zone moves it off the monitor's top edge.
    fn surface_origin(&self, _monitor: &str) -> Option<(i32, i32)> {
        None
    }

    /// The compositor's own process, which leaving the session watches and never signals.
    fn process(&self) -> Result<i32, String> {
        Err(format!("{} cannot name its process", Self::NAME))
    }

    /// Every window, with the process behind it.
    fn clients(&self) -> Result<Vec<Client>, String> {
        Err(format!("{} cannot list its windows", Self::NAME))
    }

    fn layers(&self) -> Result<Vec<Layer>, String> {
        Err(format!("{} cannot list its layers", Self::NAME))
    }

    /// Ends the session, as logging out does.
    fn exit(&self) -> Result<(), String> {
        Err(format!("{} cannot end the session", Self::NAME))
    }

    /// A socket that turns readable as windows come and go, read only to know something changed.
    fn window_changes(&self) -> Result<UnixStream, String> {
        Err(format!("{} cannot say when its windows change", Self::NAME))
    }

    /// Every keybind of its config.
    fn keybinds(&self) -> Result<Vec<Keybind>, String> {
        Err(format!("{} cannot list its keybinds", Self::NAME))
    }

    /// Does what the keybind `run` came from does.
    fn run_keybind(&self, _run: &str) -> Result<(), String> {
        Err(format!("{} cannot run a keybind", Self::NAME))
    }

    /// Turns every screen on or off, keeping what is on them.
    fn power_screens(&self, _on: bool) -> Result<(), String> {
        Err(format!("{} cannot turn the screens off", Self::NAME))
    }
}

pub trait Backend: Send + Sync {
    fn focus_relative(&self, step: i32);
    fn focus_window(&self, address: &str);
    fn close_window(&self, address: &str) -> Result<(), String>;
    fn top_gap(&self) -> Option<f32>;
    fn focused_class(&self) -> Option<String>;
    fn focused_monitor(&self) -> Option<String>;
    fn surface_origin(&self, monitor: &str) -> Option<(i32, i32)>;
    fn process(&self) -> Result<i32, String>;
    fn clients(&self) -> Result<Vec<Client>, String>;
    fn layers(&self) -> Result<Vec<Layer>, String>;
    fn exit(&self) -> Result<(), String>;
    fn window_changes(&self) -> Result<UnixStream, String>;
    fn display_name(&self) -> &'static str;
    fn keybinds(&self) -> Result<Vec<Keybind>, String>;
    fn run_keybind(&self, run: &str) -> Result<(), String>;
    fn power_screens(&self, on: bool) -> Result<(), String>;
}

impl<C: Compositor> Backend for C {
    fn focus_relative(&self, step: i32) {
        Compositor::focus_relative(self, step);
    }

    fn focus_window(&self, address: &str) {
        Compositor::focus_window(self, address);
    }

    fn close_window(&self, address: &str) -> Result<(), String> {
        Compositor::close_window(self, address)
    }

    fn top_gap(&self) -> Option<f32> {
        Compositor::top_gap(self)
    }

    fn focused_class(&self) -> Option<String> {
        Compositor::focused_class(self)
    }

    fn focused_monitor(&self) -> Option<String> {
        Compositor::focused_monitor(self)
    }

    fn surface_origin(&self, monitor: &str) -> Option<(i32, i32)> {
        Compositor::surface_origin(self, monitor)
    }

    fn process(&self) -> Result<i32, String> {
        Compositor::process(self)
    }

    fn clients(&self) -> Result<Vec<Client>, String> {
        Compositor::clients(self)
    }

    fn layers(&self) -> Result<Vec<Layer>, String> {
        Compositor::layers(self)
    }

    fn exit(&self) -> Result<(), String> {
        Compositor::exit(self)
    }

    fn window_changes(&self) -> Result<UnixStream, String> {
        Compositor::window_changes(self)
    }

    fn display_name(&self) -> &'static str {
        C::DISPLAY_NAME
    }

    fn keybinds(&self) -> Result<Vec<Keybind>, String> {
        Compositor::keybinds(self)
    }

    fn run_keybind(&self, run: &str) -> Result<(), String> {
        Compositor::run_keybind(self, run)
    }

    fn power_screens(&self, on: bool) -> Result<(), String> {
        Compositor::power_screens(self, on)
    }
}

static BACKEND: OnceLock<Arc<dyn Backend>> = OnceLock::new();

pub fn backend() -> Option<Arc<dyn Backend>> {
    BACKEND.get().cloned()
}

pub(super) fn try_start<C: Compositor>() -> Option<UnboundedReceiver<Snapshot>> {
    if !C::detect() {
        return None;
    }
    let (sender, snapshots) = unbounded();
    let Some(compositor) = C::start(Feed::new(C::NAME, sender)) else {
        warn!(compositor = C::NAME, "detected but cannot connect");
        return None;
    };
    let _ = BACKEND.set(Arc::new(compositor));
    info!(compositor = C::NAME, "using the compositor");
    Some(snapshots)
}
