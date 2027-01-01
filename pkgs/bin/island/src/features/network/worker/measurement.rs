use super::super::kernel::{self, Counters};
use super::super::nm::{ETHERNET, WIFI};
use super::super::runtime::{Probes, Settings};
use super::super::state::Signal;
use super::world::World;
use crate::components::card::SLOTS;
use crate::sync::lock;
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::sync::Mutex;
use std::time::Instant;
use zbus::Connection;

const SOCKETS_EVERY: u64 = 3;

fn push(history: &mut Vec<f32>, value: f32) {
    history.push(value);
    if history.len() > SLOTS {
        let extra = history.len() - SLOTS;
        history.drain(..extra);
    }
}

fn ipv4(text: Option<&String>) -> Option<Ipv4Addr> {
    text?.parse().ok()
}

impl World {
    /// Bytes a second each way on every interface, from how its counters moved.
    pub(super) fn sample(&mut self) -> HashMap<String, Counters> {
        let now = Instant::now();
        let mut all = HashMap::new();
        for name in kernel::interfaces() {
            let counters = kernel::counters(&name);
            if let Some((before, at)) = self.counters.get(&name) {
                let seconds = now.duration_since(*at).as_secs_f64().max(0.001);
                let rx = counters.rx_bytes.saturating_sub(before.rx_bytes) as f64 / seconds;
                let tx = counters.tx_bytes.saturating_sub(before.tx_bytes) as f64 / seconds;
                self.rates.insert(name.clone(), (rx, tx));
                if self.snapshot.devices.iter().any(|device| {
                    device.interface == name && matches!(device.kind, WIFI | ETHERNET)
                }) {
                    self.pending.0 += counters.rx_bytes.saturating_sub(before.rx_bytes);
                    self.pending.1 += counters.tx_bytes.saturating_sub(before.tx_bytes);
                }
            }
            self.counters.insert(name.clone(), (counters, now));
            all.insert(name, counters);
        }
        self.counters.retain(|name, _| all.contains_key(name));
        self.rates.retain(|name, _| all.contains_key(name));
        all
    }

    pub(super) fn rate(&self, interface: &str) -> (f64, f64) {
        self.rates.get(interface).copied().unwrap_or((0.0, 0.0))
    }

    fn measure(&mut self, counters: &HashMap<String, Counters>) {
        let link = self.state.link.as_ref().map(|link| link.interface.clone());
        let (rx, tx) = link.as_deref().map_or((0.0, 0.0), |link| self.rate(link));
        let traffic = &mut self.state.traffic;
        traffic.rx_rate = rx;
        traffic.tx_rate = tx;
        push(&mut traffic.rx_history, rx as f32);
        push(&mut traffic.tx_history, tx as f32);
        traffic.sampled = Some(std::time::Instant::now());
        let vpn = self
            .state
            .active_vpn()
            .and_then(|vpn| vpn.interface.clone());
        let vpn_rate = vpn.as_deref().map_or(0.0, |vpn| {
            let (rx, tx) = self.rate(vpn);
            rx + tx
        });
        let vpn_counters = vpn
            .as_deref()
            .and_then(|vpn| counters.get(vpn))
            .copied()
            .unwrap_or_default();
        let traffic = &mut self.state.traffic;
        push(&mut traffic.vpn_history, vpn_rate as f32);
        traffic.vpn_rx = vpn_counters.rx_bytes;
        traffic.vpn_tx = vpn_counters.tx_bytes;

        let wireless = self
            .state
            .wifi
            .as_ref()
            .filter(|wifi| wifi.active().is_some())
            .and_then(|wifi| {
                kernel::wireless(&wifi.interface)
                    .map(|wireless| (wireless, counters.get(&wifi.interface).copied()))
            });
        let signal = &mut self.state.signal;
        match wireless {
            Some((wireless, counters)) => {
                signal.dbm = Some(wireless.dbm);
                signal.noise = wireless.noise;
                signal.quality = Some(wireless.quality);
                push(&mut signal.history, wireless.dbm as f32);
                let packets = counters.map_or(0, |counters| counters.tx_packets);
                if let Some((retries, sent)) = self.retries {
                    let sent = packets.saturating_sub(sent);
                    if sent > 0 {
                        let again = wireless.retries.saturating_sub(retries) as f32;
                        signal.retries = Some((again / sent as f32 * 100.0).min(100.0));
                    }
                }
                self.retries = Some((wireless.retries, packets));
            }
            None => {
                *signal = Signal {
                    history: std::mem::take(&mut signal.history),
                    ..Signal::default()
                };
                self.retries = None;
            }
        }
    }

    fn probes(&mut self, probes: &Mutex<Probes>, settings: &Settings) {
        let link = self.state.link.as_ref();
        let mut probes = lock(probes);
        probes.gateway_address = ipv4(link.and_then(|link| link.gateway.as_ref()));
        probes.dns_address = ipv4(link.and_then(|link| link.dns.first()));
        let latency = &mut self.state.latency;
        latency.target = settings.latency_target.to_string();
        if probes.round != self.probes_seen.0 {
            self.probes_seen.0 = probes.round;
            latency.gateway = probes.gateway;
            latency.internet = probes.internet;
            push(&mut latency.gateway_history, probes.gateway.unwrap_or(0.0));
            push(
                &mut latency.internet_history,
                probes.internet.unwrap_or(0.0),
            );
            latency.sampled = Some(std::time::Instant::now());
            let lost = probes
                .answered
                .iter()
                .filter(|answered| !**answered)
                .count();
            latency.loss = lost as f32 / probes.answered.len().max(1) as f32;
        }
        if probes.lookups != self.probes_seen.1 {
            self.probes_seen.1 = probes.lookups;
            let dns = &mut self.state.dns;
            dns.lookup = probes.lookup;
            push(&mut dns.history, probes.lookup.unwrap_or(0.0));
            dns.sampled = Some(std::time::Instant::now());
        }
    }

    /// Forgets how far away the internet was once another address stands for it.
    pub(super) fn retarget(&mut self, probes: &Mutex<Probes>, settings: &Settings) {
        let latency = &mut self.state.latency;
        let target = settings.latency_target.to_string();
        if latency.target == target {
            return;
        }
        latency.target = target;
        latency.internet = None;
        latency.internet_history.fill(0.0);
        latency.loss = 0.0;
        lock(probes).answered.clear();
    }

    /// What the charts show, measured while the panel is open.
    pub(super) fn measure_all(
        &mut self,
        connection: &Connection,
        probes: &Mutex<Probes>,
        settings: &Settings,
    ) {
        self.samples += 1;
        let counters = self.sample();
        self.build(connection, &counters);
        self.measure(&counters);
        self.probes(probes, settings);
        if self.samples % SOCKETS_EVERY == 1 {
            let (sockets, ports) = kernel::sockets_and_ports(&mut self.owners);
            self.state.sockets = sockets;
            self.state.ports = ports;
            self.state.routes = kernel::routes();
        }
        self.usage(false);
    }
}

#[cfg(test)]
#[path = "measurement_test.rs"]
mod tests;
