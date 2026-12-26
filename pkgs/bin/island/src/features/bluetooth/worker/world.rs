use super::super::agent::Asked;
use super::super::bluez::{self, Adapter, Objects};
use super::super::state::{Asking, Busy, State};
use crate::sync::lock;
use crate::time::now;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

#[derive(Default)]
pub(super) struct World {
    pub(super) objects: Objects,
    pub(super) adapter: Option<Adapter>,
    pub(super) busy: HashMap<String, Busy>,
    pub(super) since: HashMap<String, i64>,
    pub(super) connected: HashSet<String>,
    /// The first read has happened, so a device connected after it is one island saw connect.
    pub(super) loaded: bool,
    pub(super) scan: u64,
    pub(super) visible_until: Option<i64>,
    pub(super) state: State,
}

impl World {
    pub(super) fn build(
        &mut self,
        asked: &Mutex<Asked>,
        visible: &Mutex<bool>,
        trusted: &Mutex<HashSet<String>>,
    ) {
        let parsed = bluez::parse(&self.objects);
        let available = parsed.is_some();
        let (adapter, mut devices) = parsed.unwrap_or_default();
        let at = now();
        let connected: HashSet<String> = devices
            .iter()
            .filter(|device| device.connected)
            .map(|device| device.path.clone())
            .collect();
        for path in connected.difference(&self.connected) {
            if self.loaded {
                self.since.insert(path.clone(), at);
            }
        }
        self.since.retain(|path, _| connected.contains(path));
        self.connected = connected;
        self.loaded = true;
        for device in &mut devices {
            device.busy = self.busy.get(&device.path).copied();
            device.since = self.since.get(&device.path).copied();
        }
        if !adapter.discoverable && self.state.discoverable {
            self.visible_until = None;
        }
        *lock(visible) = adapter.discoverable;
        *lock(trusted) = devices
            .iter()
            .filter(|device| device.trusted)
            .map(|device| device.path.clone())
            .collect();
        let asking = lock(asked).current.clone().map(|ask| Asking {
            id: ask.id,
            device: devices
                .iter()
                .find(|device| device.path == ask.device)
                .map_or_else(|| "a device".to_owned(), |device| device.name.clone()),
            question: ask.question,
        });
        self.state = State {
            available,
            powered: adapter.powered,
            discovering: adapter.discovering,
            discoverable: adapter.discoverable,
            visible_until: self.visible_until.filter(|_| adapter.discoverable),
            name: adapter.name.clone(),
            address: adapter.address.clone(),
            devices,
            asking,
        };
        self.adapter = available.then_some(adapter);
    }

    pub(super) fn adapter_path(&self) -> Option<String> {
        self.adapter.as_ref().map(|adapter| adapter.path.clone())
    }
}
