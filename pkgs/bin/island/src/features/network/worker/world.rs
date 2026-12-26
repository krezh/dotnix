use super::super::kernel::{self, Counters};
use super::super::nm::{Saved, Snapshot};
use super::super::state::{Internet, Joining, State};
use super::connections::Join;
use std::collections::HashMap;
use std::time::Instant;

/// What the bar shows, so the islands hear of nothing else while the panel is closed.
#[derive(Clone, PartialEq, Default)]
pub(super) struct Glance {
    reachable: bool,
    wifi: Option<(bool, Option<String>, u8, bool)>,
    wired: Option<bool>,
    on_cable: bool,
    vpn: bool,
    joining: Option<Joining>,
    internet: Internet,
}

impl Glance {
    pub(super) fn of(state: &State) -> Self {
        Self {
            reachable: state.reachable,
            wifi: state.wifi.as_ref().map(|wifi| {
                let active = wifi.active();
                (
                    wifi.enabled,
                    active.map(|network| network.ssid.clone()),
                    active.map_or(0, |network| network.strength / 10),
                    wifi.scanning,
                )
            }),
            wired: state.wired.as_ref().map(|wired| wired.active),
            on_cable: state.on_cable(),
            vpn: state.active_vpn().is_some(),
            joining: state.joining.clone(),
            internet: state.internet,
        }
    }
}

#[derive(Default)]
pub(super) struct World {
    pub(super) state: State,
    pub(super) snapshot: Snapshot,
    pub(super) saved: Vec<Saved>,
    pub(super) counters: HashMap<String, (Counters, Instant)>,
    pub(super) rates: HashMap<String, (f64, f64)>,
    pub(super) vpn_since: HashMap<String, i64>,
    pub(super) seen_vpns: bool,
    pub(super) joining: Option<Join>,
    pub(super) scan: Option<(Instant, i64)>,
    pub(super) pending: (u64, u64),
    pub(super) day: String,
    pub(super) stored: Vec<(String, u64, u64)>,
    pub(super) retries: Option<(u64, u64)>,
    pub(super) probes_seen: (u64, u64),
    pub(super) samples: u64,
    pub(super) flushed: Option<Instant>,
    pub(super) dirty: bool,
    pub(super) published: Option<Glance>,
    pub(super) owners: kernel::Owners,
}

#[cfg(test)]
#[path = "world_test.rs"]
mod tests;
