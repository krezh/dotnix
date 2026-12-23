use std::{
    sync::mpsc::{self, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

use super::{changes, sampler::Sampler, stats::SysStats};
use crate::{
    components::chart,
    supervisor::{self, Ended},
    sync::{Watchers, Watching},
};

enum Wake {
    /// Someone started watching.
    Watched,
    /// What the sampler found changed; it looks again at its next reading.
    Changed,
}

#[derive(Clone)]
pub struct Samples {
    watchers: Watchers,
    wake: Sender<Wake>,
}

impl Samples {
    /// The costly readings (processes, drives, sensors) are taken only while one is held.
    pub fn watch(&self) -> Watching {
        self.watchers.watch(|| {
            let _ = self.wake.send(Wake::Watched);
        })
    }
}

/// How often the system is read while something shows it.
pub const INTERVAL: Duration = chart::SAMPLE_EVERY;
/// Between the two process scans a CPU share needs, when someone starts watching.
const FIRST_LOOK: Duration = Duration::from_millis(500);

/// Reads the system on a thread of its own, giving `publish` each reading with when the histories
/// last grew; it stops once `publish` says nothing wants them.
pub fn watch(mut publish: impl FnMut(&SysStats, Instant) -> bool + Send + 'static) -> Samples {
    let mut sampler = Sampler::default();
    sampler.sample(true);
    let watchers = Watchers::default();
    let (wake, woken) = mpsc::channel();
    let changed = wake.clone();
    supervisor::spawn("island-sys-changes", move || {
        if let Err(error) = changes::follow(|| changed.send(Wake::Changed).is_ok()) {
            tracing::warn!("cannot hear mounts and devices change: {error}");
        }
    });
    let watched = watchers.clone();
    let spawned = supervisor::supervise("sys", move || {
        let mut sampled = Instant::now();
        if !publish(&sampler.stats, sampled) {
            return Ended::Unwanted;
        }
        let mut next = sampled + INTERVAL;
        let mut stale = false;
        loop {
            match woken.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(Wake::Changed) => {
                    stale = true;
                    continue;
                }
                Ok(Wake::Watched) => {
                    sampler.read_instant();
                    if !publish(&sampler.stats, sampled) {
                        return Ended::Unwanted;
                    }
                    // Fresh costly readings now, rather than up to an interval of stale ones.
                    sampler.scan_processes();
                    std::thread::sleep(FIRST_LOOK);
                    sampler.read_processes();
                    sampler.look();
                    if !publish(&sampler.stats, sampled) {
                        return Ended::Unwanted;
                    }
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ended::Unwanted,
            }
            if stale {
                sampler.rediscover();
                stale = false;
            }
            sampled = Instant::now();
            next = sampled + INTERVAL;
            let watching = watched.watching();
            sampler.sample(watching);
            if watching && !publish(&sampler.stats, sampled) {
                return Ended::Unwanted;
            }
        }
    });
    if let Err(error) = spawned {
        tracing::error!("system sampler failed to start: {error}");
    }
    Samples { watchers, wake }
}
