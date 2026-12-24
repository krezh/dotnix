use std::{
    collections::VecDeque,
    net::Ipv4Addr,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use chrono::{Days, Local};
use futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};
use serde::Deserialize;
use tracing::warn;

use super::{probe, state::State, worker};
use crate::{
    components::chart,
    features::{Current, Feed},
    resume,
    secret::SecretString,
    supervisor,
    sync::{Watchers, Watching, lock},
};

/// How often what the charts show is measured, while the panel is open.
pub(super) const SAMPLE_EVERY: Duration = chart::SAMPLE_EVERY;
pub(super) const PROBE_EVERY: Duration = chart::SAMPLE_EVERY;

/// How far a history sampled `every` so often has scrolled since it last grew, 0 to 1, so its
/// chart slides on the history's own clock.
pub(super) fn phase(sampled: Option<std::time::Instant>, every: Duration) -> chart::Phase {
    chart::Phase { sampled, every }
}

const PROBE_TIMEOUT: Duration = Duration::from_millis(1500);
/// Pings to the internet that the loss is counted over.
const LOSS_WINDOW: usize = 20;
/// Every so many probes, a DNS lookup too.
const LOOKUP_EVERY: u64 = 5;

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Settings {
    /// An address on the internet to time pings to.
    pub latency_target: String,
    /// A name whose lookup is timed.
    pub dns_probe: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            latency_target: "1.1.1.1".to_owned(),
            dns_probe: "example.com".to_owned(),
        }
    }
}

pub(super) enum Request {
    /// On, off, or the other way when `None`.
    Wifi(Option<bool>),
    Scan,
    /// A saved network, or an open one.
    Connect(String),
    Join(String, SecretString),
    Disconnect,
    Forget(String),
    Vpn(String, Option<bool>),
    /// The panel opened.
    Watch,
    /// Time to measure what the charts show, while the panel is open.
    Sample,
    /// A new day began, so the day's data used is written down.
    Midnight,
    /// Something may have moved on without a signal saying so, such as a join that timed out.
    Refresh,
    /// The settings changed, so what is probed may have.
    Reloaded,
}

/// Written by hand so a joined network's password never reaches the logs.
impl std::fmt::Debug for Request {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Wifi(on) => formatter.debug_tuple("Wifi").field(on).finish(),
            Self::Scan => formatter.write_str("Scan"),
            Self::Connect(name) => formatter.debug_tuple("Connect").field(name).finish(),
            Self::Join(ssid, _) => formatter
                .debug_tuple("Join")
                .field(ssid)
                .finish_non_exhaustive(),
            Self::Disconnect => formatter.write_str("Disconnect"),
            Self::Forget(name) => formatter.debug_tuple("Forget").field(name).finish(),
            Self::Vpn(name, on) => formatter.debug_tuple("Vpn").field(name).field(on).finish(),
            Self::Watch => formatter.write_str("Watch"),
            Self::Sample => formatter.write_str("Sample"),
            Self::Midnight => formatter.write_str("Midnight"),
            Self::Refresh => formatter.write_str("Refresh"),
            Self::Reloaded => formatter.write_str("Reloaded"),
        }
    }
}

/// What the probes last measured; `round` moves on with each.
#[derive(Debug, Default)]
pub(super) struct Probes {
    pub round: u64,
    pub gateway: Option<f32>,
    pub internet: Option<f32>,
    pub answered: VecDeque<bool>,
    pub lookup: Option<f32>,
    pub lookups: u64,
    /// Where to send them: the gateway and the DNS server, as the worker last saw them.
    pub gateway_address: Option<Ipv4Addr>,
    pub dns_address: Option<Ipv4Addr>,
}

#[derive(Clone)]
pub struct Network {
    requests: UnboundedSender<Request>,
    watched: Watchers,
    settings: Current<Settings>,
}

/// Asks for a sample each second while the panel is open, and sleeps while it is not.
fn sampler(watched: &Watchers, requests: &UnboundedSender<Request>) {
    loop {
        watched.wait();
        while watched.watching() {
            if requests.unbounded_send(Request::Sample).is_err() {
                return;
            }
            thread::sleep(SAMPLE_EVERY);
        }
    }
}

/// Wakes the worker as each day begins.
fn midnight(requests: &UnboundedSender<Request>) {
    let (wake, woken) = std::sync::mpsc::channel();
    let waker = wake.clone();
    resume::listen(move || {
        let _ = waker.send(());
    });
    let mut day = Local::now().date_naive();
    loop {
        let now = Local::now();
        let next = now
            .date_naive()
            .checked_add_days(Days::new(1))
            .and_then(|day| day.and_hms_opt(0, 0, 1))
            .and_then(|at| at.and_local_timezone(Local).earliest());
        let wait = next.map_or(Duration::from_secs(3600), |next| {
            (next - now).to_std().unwrap_or(Duration::from_secs(60))
        });
        let _ = woken.recv_timeout(wait);
        let today = Local::now().date_naive();
        if today != day {
            day = today;
            if requests.unbounded_send(Request::Midnight).is_err() {
                return;
            }
        }
    }
}

fn target(settings: &Settings) -> Option<Ipv4Addr> {
    let target = settings.latency_target.parse().ok();
    if target.is_none() {
        warn!(
            target = settings.latency_target,
            "latency_target is not an IPv4 address; pinging only the gateway"
        );
    }
    target
}

fn probe_loop(watched: &Watchers, probes: &Mutex<Probes>, latest: &Current<Settings>) {
    let mut settings = latest.get();
    let mut target = self::target(&settings);
    let mut sequence: u16 = 0;
    loop {
        watched.wait();
        while watched.watching() {
            let now = latest.get();
            if !Arc::ptr_eq(&now, &settings) {
                target = self::target(&now);
                settings = now;
            }
            let (gateway_address, dns_address, round) = {
                let probes = lock(&probes);
                (probes.gateway_address, probes.dns_address, probes.round)
            };
            let (to_gateway, to_internet) = (sequence.wrapping_add(1), sequence.wrapping_add(2));
            sequence = to_internet;
            // At once, so one that times out does not hold up the others' charts.
            let (gateway, internet, lookup) = thread::scope(|scope| {
                let gateway = scope.spawn(|| {
                    gateway_address
                        .and_then(|address| probe::ping(address, to_gateway, PROBE_TIMEOUT))
                });
                let internet = scope.spawn(|| {
                    target.and_then(|address| probe::ping(address, to_internet, PROBE_TIMEOUT))
                });
                let lookup = (round % LOOKUP_EVERY == 0).then(|| {
                    dns_address.and_then(|server| {
                        probe::lookup(server, &settings.dns_probe, PROBE_TIMEOUT)
                    })
                });
                (
                    gateway.join().ok().flatten(),
                    internet.join().ok().flatten(),
                    lookup,
                )
            });
            if !Arc::ptr_eq(&latest.get(), &settings) {
                // Measured to where the settings no longer say.
                continue;
            }
            {
                let mut probes = lock(&probes);
                probes.round += 1;
                probes.gateway = gateway;
                probes.internet = internet;
                if target.is_some() {
                    probes.answered.push_back(internet.is_some());
                    while probes.answered.len() > LOSS_WINDOW {
                        probes.answered.pop_front();
                    }
                }
                if let Some(lookup) = lookup {
                    probes.lookup = lookup;
                    probes.lookups += 1;
                }
            }
            thread::sleep(PROBE_EVERY);
        }
    }
}

impl Network {
    pub(super) fn start(feed: Feed<State>) -> Self {
        let settings: Current<Settings> = feed.current();
        let (requests, received) = mpsc::unbounded();
        let received: Arc<Mutex<UnboundedReceiver<Request>>> = Arc::new(Mutex::new(received));
        let watched = Watchers::default();
        let probes = Arc::new(Mutex::new(Probes::default()));
        {
            let (watched, probes, settings) = (watched.clone(), probes.clone(), settings.clone());
            supervisor::spawn("island-network-probe", move || {
                probe_loop(&watched, &probes, &settings)
            });
        }
        {
            let (watched, requests) = (watched.clone(), requests.clone());
            supervisor::spawn("island-network-sample", move || {
                sampler(&watched, &requests)
            });
        }
        {
            let requests = requests.clone();
            supervisor::spawn("island-network-midnight", move || midnight(&requests));
        }
        let shared = watched.clone();
        let sender = requests.clone();
        let latest = settings.clone();
        feed.supervise(move |feed| {
            worker::run(feed, &received, &sender, &shared, &probes, &latest)
        });
        Self {
            requests,
            watched,
            settings,
        }
    }

    pub(super) fn reload(&self, settings: Option<&toml::Value>) {
        self.settings.set(settings);
        self.send(Request::Reloaded);
    }

    pub(super) fn send(&self, request: Request) {
        let _ = self.requests.unbounded_send(request);
    }

    /// The panel is in view: the worker measures what it shows until it is not.
    pub(super) fn watch(&self) -> Watching {
        self.watched.watch(|| self.send(Request::Watch))
    }
}
