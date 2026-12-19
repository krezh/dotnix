//! The apps open as the session ends, and closing them: their windows asked to close, then what
//! has no window sent SIGTERM, and every one of them SIGKILL if forced. Nothing is signalled that
//! is not still the process found, nor anything island itself runs under.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

use rustix::{event::PollFd, process::Signal};

use super::{
    changes::Changes,
    process::{self, Identity, Process},
};
use crate::{
    compositor::{self, Backend},
    wm::{Client, Layer},
};

/// How often windows still open are asked again.
pub const ASK_AGAIN: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Open {
    /// A window's address, or a process's number for one without a window.
    pub key: String,
    pub address: String,
    pub class: String,
    pub title: String,
    pub pid: i32,
    pub window: bool,
    identity: Option<Identity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    Client(Option<Identity>),
    Layer(Option<Identity>),
    Child(Identity),
}

impl Source {
    fn expected(self) -> Option<Identity> {
        match self {
            Self::Client(expected) | Self::Layer(expected) => expected,
            Self::Child(expected) => Some(expected),
        }
    }
}

pub struct Apps {
    backend: Arc<dyn Backend>,
    open: Vec<Open>,
    processes: HashMap<Identity, Process>,
    compositor: Process,
    termed: HashSet<Identity>,
    asked_at: Option<Instant>,
    forced: bool,
}

impl Apps {
    /// Every window, every layer's process, and every other process the compositor started, but
    /// for island and whatever it runs under, and Xwayland.
    pub fn find() -> Result<Self, String> {
        let backend = compositor::backend().ok_or("island follows no compositor")?;
        let pid = backend.process()?;
        let compositor = Process::open(pid)?.ok_or("the compositor is no longer running")?;
        let mut kept = process::ancestors()?;
        kept.insert(pid);
        let clients = clients(backend.as_ref())?;
        let layers = backend.layers()?;
        let children = process::children_of(pid)?;
        let child_identities: HashMap<i32, Identity> = children
            .iter()
            .map(|child| (child.identity.pid, child.identity))
            .collect();
        let mut candidates: Vec<(Open, Source)> = clients
            .iter()
            .filter(|client| !kept.contains(&client.pid))
            .map(|client| {
                (
                    Open {
                        key: client.address.clone(),
                        address: client.address.clone(),
                        class: client.class.clone(),
                        title: client.title.clone(),
                        pid: client.pid,
                        window: true,
                        identity: None,
                    },
                    Source::Client(child_identities.get(&client.pid).copied()),
                )
            })
            .collect();
        let windowed = windowed(&clients);
        let mut alone = HashSet::new();
        for layer in layers {
            if layer.pid <= 0 {
                return Err(format!("layer {} names no process", layer.namespace));
            }
            if !kept.contains(&layer.pid)
                && !windowed.contains(&layer.pid)
                && alone.insert(layer.pid)
            {
                candidates.push((
                    Open {
                        key: format!("pid-{}", layer.pid),
                        address: String::new(),
                        class: layer.namespace,
                        title: String::new(),
                        pid: layer.pid,
                        window: false,
                        identity: None,
                    },
                    Source::Layer(child_identities.get(&layer.pid).copied()),
                ));
            }
        }
        for child in children {
            let pid = child.identity.pid;
            if child.name != "Xwayland"
                && !kept.contains(&pid)
                && !windowed.contains(&pid)
                && alone.insert(pid)
            {
                candidates.push((
                    Open {
                        key: format!("pid-{pid}"),
                        address: String::new(),
                        class: child.name,
                        title: String::new(),
                        pid,
                        window: false,
                        identity: None,
                    },
                    Source::Child(child.identity),
                ));
            }
        }
        let mut processes = HashMap::new();
        let mut identities = HashMap::new();
        for (app, source) in &mut candidates {
            if app.pid <= 0 {
                continue;
            }
            let identity = match identities.get(&app.pid) {
                Some(identity) => *identity,
                None => {
                    let found = Process::open_for(app.pid, source.expected())?;
                    let identity = accept_opened(app.pid, found, &mut kept, &mut processes);
                    identities.insert(app.pid, identity);
                    identity
                }
            };
            app.identity = identity;
        }
        let confirmed_clients = self::clients(backend.as_ref())?;
        let confirmed_layers = backend.layers()?;
        let mut open: Vec<Open> = candidates
            .into_iter()
            .filter(|(app, source)| {
                !kept.contains(&app.pid)
                    && confirmed(app, *source, &confirmed_clients, &confirmed_layers)
            })
            .map(|(app, _)| app)
            .collect();
        let live_identities: HashSet<Identity> =
            open.iter().filter_map(|app| app.identity).collect();
        processes.retain(|identity, _| live_identities.contains(identity));
        open.sort_by(|left, right| {
            (&left.class, &left.title, left.pid).cmp(&(&right.class, &right.title, right.pid))
        });
        if !compositor.alive()? {
            return Err("the compositor exited while its apps were being found".to_owned());
        }
        Ok(Self {
            backend,
            open,
            processes,
            compositor,
            termed: HashSet::new(),
            asked_at: None,
            forced: false,
        })
    }

    pub fn open(&self) -> &[Open] {
        &self.open
    }

    /// The compositor's word each time its windows change.
    pub fn changes(&self) -> Result<Changes, String> {
        Changes::follow(self.backend.as_ref())
    }

    /// Ends the session through the compositor, as logging out does.
    pub fn exit(&self) -> Result<(), String> {
        self.backend.exit()
    }

    /// Every app has closed, or been killed.
    pub fn done(&self) -> bool {
        self.open.is_empty() || self.forced
    }

    /// What to wait on: each process still followed, and the compositor's own.
    pub fn fds(&self) -> impl Iterator<Item = PollFd<'_>> {
        self.processes
            .values()
            .map(Process::fd)
            .chain([self.compositor.fd()])
    }

    /// When windows still open are next asked again.
    pub fn next_ask(&self) -> Option<Instant> {
        self.asked_at.map(|at| at + ASK_AGAIN)
    }

    /// Asks what is open to close, and sees what has: windows are asked again every `ASK_AGAIN`.
    pub fn close(&mut self) -> Result<(), String> {
        if !self.compositor.alive()? {
            return Err("the compositor exited before its apps had closed".to_owned());
        }
        let clients = clients(self.backend.as_ref())?;
        let mut living = HashSet::new();
        for (identity, found) in &self.processes {
            if found.alive()? {
                living.insert(*identity);
            }
        }
        self.processes
            .retain(|identity, _| living.contains(identity));
        self.open.retain(|app| still_open(app, &clients, &living));
        let again = self.asked_at.is_none_or(|at| at.elapsed() >= ASK_AGAIN);
        let windowed = windowed(&clients);
        let mut signals = HashSet::new();
        for app in &self.open {
            if again
                && app.window
                && window_present(app, &clients)
                && app
                    .identity
                    .is_none_or(|identity| living.contains(&identity))
            {
                self.backend.close_window(&app.address)?;
            }
            if let Some(identity) = app.identity
                && should_term(identity, &living, &windowed, &self.termed, again)
            {
                signals.insert(identity);
            }
        }
        for identity in signals {
            if let Some(found) = self.processes.get(&identity) {
                found.signal(Signal::TERM)?;
            }
            self.termed.insert(identity);
        }
        if again {
            self.asked_at = Some(Instant::now());
        }
        Ok(())
    }

    /// Kills `key`'s process, or, without one, refuses rather than kill blind.
    pub fn kill(&mut self, key: &str) -> Result<(), String> {
        let Some(app) = self.open.iter().find(|app| app.key == key) else {
            return Ok(());
        };
        match app
            .identity
            .and_then(|identity| self.processes.get(&identity))
        {
            Some(found) => found.signal(Signal::KILL),
            None if app.window => Err(format!(
                "cannot force {} to quit: its process is unknown",
                app.class
            )),
            None => Ok(()),
        }
    }

    /// Every app is killed, so leaving need not wait for the last of them to go.
    pub fn forced(&mut self) {
        self.forced = true;
    }
}

/// The compositor's windows, each named once.
fn clients(backend: &dyn Backend) -> Result<Vec<Client>, String> {
    let mut clients = backend.clients()?;
    clients.retain(|client| {
        let named = !client.address.is_empty();
        if !named {
            tracing::warn!(class = %client.class, "the compositor named a window with nothing; leaving it out");
        }
        named
    });
    let mut seen = HashSet::new();
    for client in &clients {
        if !seen.insert(&client.address) {
            return Err(format!(
                "the compositor named window {} twice",
                client.address
            ));
        }
    }
    Ok(clients)
}

fn windowed(clients: &[Client]) -> HashSet<i32> {
    clients
        .iter()
        .filter(|client| client.pid > 0)
        .map(|client| client.pid)
        .collect()
}

pub fn still_open(app: &Open, clients: &[Client], living: &HashSet<Identity>) -> bool {
    app.identity
        .is_some_and(|identity| living.contains(&identity))
        || (app.window && window_present(app, clients))
}

pub fn window_present(app: &Open, clients: &[Client]) -> bool {
    clients
        .iter()
        .any(|client| client.address == app.address && client.pid == app.pid)
}

pub(super) fn accept_opened(
    pid: i32,
    found: Option<(Process, String)>,
    kept: &mut HashSet<i32>,
    processes: &mut HashMap<Identity, Process>,
) -> Option<Identity> {
    let (found, name) = found?;
    if name == "Xwayland" {
        kept.insert(pid);
        return None;
    }
    let identity = found.identity;
    processes.insert(identity, found);
    Some(identity)
}

pub(super) fn confirmed(
    app: &Open,
    source: Source,
    clients: &[Client],
    layers: &[Layer],
) -> bool {
    match source {
        Source::Client(expected) => {
            window_present(app, clients)
                && expected.is_none_or(|expected| {
                    app.identity.is_none_or(|identity| identity == expected)
                })
        }
        Source::Layer(expected) => {
            app.identity.is_some()
                && expected.is_none_or(|expected| app.identity == Some(expected))
                && layers
                    .iter()
                    .any(|layer| layer.pid == app.pid && layer.namespace == app.class)
        }
        Source::Child(expected) => app.identity == Some(expected),
    }
}

/// A process with no window left is sent SIGTERM once, and again each time windows are asked again.
pub fn should_term(
    identity: Identity,
    living: &HashSet<Identity>,
    windowed: &HashSet<i32>,
    termed: &HashSet<Identity>,
    again: bool,
) -> bool {
    living.contains(&identity)
        && !windowed.contains(&identity.pid)
        && (again || !termed.contains(&identity))
}

#[cfg(test)]
pub fn open_for_test(key: &str, pid: i32, window: bool, identity: Option<Identity>) -> Open {
    Open {
        key: key.to_owned(),
        address: key.to_owned(),
        class: "Editor".to_owned(),
        title: "Unsaved".to_owned(),
        pid,
        window,
        identity,
    }
}

#[cfg(test)]
#[path = "apps_test.rs"]
mod tests;
