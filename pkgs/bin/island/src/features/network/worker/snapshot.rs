use super::super::kernel::{self, Counters};
use super::super::nm::{self, ETHERNET, WIFI};
use super::super::state::{
    AccessPoint, Activity, Interface, Internet, Link, LinkKind, Vpn, Wifi, Wired,
};
use super::world::World;
use std::collections::HashMap;
use std::time::Duration;
use tracing::warn;
use zbus::{Connection, OwnedObjectPath, block_on};

const SCAN_TIMEOUT: Duration = Duration::from_secs(15);

impl World {
    fn read(&mut self, connection: &Connection) {
        match block_on(nm::snapshot(connection)) {
            Ok(snapshot) => {
                if !self.state.reachable {
                    self.dirty = true;
                }
                self.snapshot = snapshot;
                self.state.reachable = true;
                self.state.internet = Internet::from_nm(self.snapshot.connectivity);
            }
            Err(error) => {
                if self.state.reachable {
                    warn!("cannot read NetworkManager: {error}");
                }
                self.state.reachable = false;
                return;
            }
        }
        if self.dirty {
            match block_on(nm::saved(connection)) {
                Ok(saved) => {
                    self.saved = saved;
                    self.dirty = false;
                }
                Err(error) => warn!("cannot read the saved connections: {error}"),
            }
        }
    }

    pub(super) fn build(&mut self, connection: &Connection, counters: &HashMap<String, Counters>) {
        let snapshot = &self.snapshot;
        let active_of =
            |saved: &OwnedObjectPath| snapshot.active.iter().find(|active| &active.saved == saved);
        self.state.wifi = self.wifi_device().map(|device| {
            let wireless = device.wireless.as_ref();
            let mut networks: Vec<AccessPoint> = Vec::new();
            for (path, ap) in wireless
                .map(|wireless| wireless.access_points.as_slice())
                .unwrap_or_default()
            {
                if ap.ssid.is_empty() {
                    continue;
                }
                let mut ap = ap.clone();
                ap.active = wireless.is_some_and(|wireless| &wireless.active_ap == path);
                ap.saved = self.saved_wifi(&ap.ssid).is_some();
                match networks.iter_mut().find(|known| known.ssid == ap.ssid) {
                    Some(known) if known.strength < ap.strength || ap.active => {
                        let active = known.active || ap.active;
                        *known = ap;
                        known.active = active;
                    }
                    Some(known) => known.active |= ap.active,
                    None => networks.push(ap),
                }
            }
            networks.sort_by(|a, b| {
                (b.active, b.saved, b.strength).cmp(&(a.active, a.saved, a.strength))
            });
            let scanning = self.scan.is_some_and(|(at, before)| {
                at.elapsed() < SCAN_TIMEOUT
                    && wireless.is_some_and(|wireless| wireless.last_scan <= before)
            });
            Wifi {
                enabled: snapshot.wireless_enabled,
                interface: device.interface.clone(),
                scanning,
                networks,
                bitrate: wireless.map_or(0, |wireless| wireless.bitrate),
            }
        });
        self.state.wired = snapshot
            .devices
            .iter()
            .find(|device| device.kind == ETHERNET)
            .map(|device| {
                let counters = counters.get(&device.interface).copied().unwrap_or_default();
                let name = snapshot
                    .active
                    .iter()
                    .find(|active| active.path == device.active)
                    .map_or_else(|| "Ethernet".to_owned(), |active| active.name.clone());
                Wired {
                    interface: device.interface.clone(),
                    name,
                    carrier: device.wired.is_some_and(|wired| wired.carrier),
                    active: device.activated,
                    speed: device.wired.map_or(0, |wired| wired.speed),
                    mac: device.mac.clone(),
                    errors: counters.errors,
                    drops: counters.drops,
                    carrier_changes: counters.carrier_changes,
                }
            });
        let now = crate::time::now();
        let mut vpns = Vec::new();
        for saved in self.saved.iter().filter(|saved| saved.is_vpn()) {
            let active = active_of(&saved.path);
            let activity = active.map_or(Activity::Off, |active| active.activity);
            let interface = active
                .and_then(|active| active.devices.first())
                .and_then(|path| snapshot.devices.iter().find(|device| &device.path == path))
                .map(|device| device.interface.clone());
            let address = match active {
                Some(active) if activity == Activity::On => {
                    block_on(nm::active_address(connection, &active.ip4))
                }
                _ => None,
            };
            if activity == Activity::On {
                // Only a VPN island saw come up has a start; one up already when island started has none.
                if self.seen_vpns {
                    self.vpn_since.entry(saved.name.clone()).or_insert(now);
                }
            } else {
                self.vpn_since.remove(&saved.name);
            }
            vpns.push(Vpn {
                name: saved.name.clone(),
                kind: if saved.kind == "wireguard" {
                    "WireGuard".to_owned()
                } else {
                    "VPN".to_owned()
                },
                activity,
                address,
                interface,
                endpoint: saved.endpoint.clone(),
                since: self.vpn_since.get(&saved.name).copied(),
            });
        }
        self.seen_vpns = true;
        vpns.sort_by(|a, b| a.name.cmp(&b.name));
        self.state.vpns = vpns;
        self.state.link = snapshot
            .primary
            .as_ref()
            .and_then(|primary| {
                snapshot
                    .active
                    .iter()
                    .find(|active| &active.path == primary)
            })
            .and_then(|active| active.devices.first())
            .and_then(|path| snapshot.devices.iter().find(|device| &device.path == path))
            .map(|device| Link {
                interface: device.interface.clone(),
                name: snapshot
                    .active
                    .iter()
                    .find(|active| active.path == device.active)
                    .map(|active| active.name.clone())
                    .unwrap_or_default(),
                kind: match device.kind {
                    WIFI => LinkKind::Wifi,
                    ETHERNET => LinkKind::Wired,
                    _ => LinkKind::Other,
                },
                ipv4: device.address.ipv4.clone(),
                prefix: device.address.prefix,
                gateway: device.address.gateway.clone(),
                dns: device.address.dns.clone(),
                domain: device.address.domain.clone(),
                ipv6: device.address.ipv6.clone(),
                mtu: device.mtu,
                lease: device.address.lease,
            });
        self.state.interfaces = snapshot
            .devices
            .iter()
            .filter(|device| device.kind != 32)
            .map(|device| {
                let (rx, tx) = self.rate(&device.interface);
                Interface {
                    name: device.interface.clone(),
                    kind: nm::kind_label(device.kind).to_owned(),
                    up: device.activated || kernel::is_up(&device.interface),
                    rate: rx + tx,
                }
            })
            .collect();
    }

    /// Sets how strong one access point is; whether it is the one joined, or `None` when it is not
    /// known.
    pub(super) fn set_strength(&mut self, path: &OwnedObjectPath, strength: u8) -> Option<bool> {
        self.snapshot
            .devices
            .iter_mut()
            .filter_map(|device| device.wireless.as_mut())
            .find_map(|wireless| {
                let (_, ap) = wireless
                    .access_points
                    .iter_mut()
                    .find(|(at, _)| *at == *path)?;
                ap.strength = strength;
                Some(&wireless.active_ap == path)
            })
    }

    /// Lays the state out again from what is known, without asking NetworkManager.
    pub(super) fn rebuild(&mut self, connection: &Connection) {
        let counters: HashMap<String, Counters> = self
            .counters
            .iter()
            .map(|(name, (counters, _))| (name.clone(), *counters))
            .collect();
        self.build(connection, &counters);
    }

    /// After NetworkManager said something changed: read it again, and see how a join is going.
    pub(super) fn refresh(&mut self, connection: &Connection) {
        self.read(connection);
        // The counters too, so data used keeps up as links come and go.
        let counters = self.sample();
        self.build(connection, &counters);
        self.follow_join(connection);
        self.usage(false);
    }
}
