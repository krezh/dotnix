use super::super::nm::{ETHERNET, WIFI};
use super::super::usage::{self, Counted};
use super::world::World;
use chrono::{Days, Local};
use std::fs;
use std::time::{Duration, Instant};
use tracing::{debug, warn};

/// The day's data used is written at most this often.
const USAGE_EVERY: Duration = Duration::from_secs(60);

fn boot_id() -> String {
    fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .map(|id| id.trim().to_owned())
        .unwrap_or_default()
}

fn today() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

impl World {
    fn counted(&self) -> Vec<Counted> {
        self.snapshot
            .devices
            .iter()
            .filter(|device| matches!(device.kind, WIFI | ETHERNET))
            .filter_map(|device| {
                let (counters, _) = self.counters.get(&device.interface)?;
                Some(Counted {
                    interface: device.interface.clone(),
                    rx: counters.rx_bytes,
                    tx: counters.tx_bytes,
                })
            })
            .collect()
    }

    /// Writes the day's data used now and then, and keeps a week of it in view.
    pub(super) fn usage(&mut self, force: bool) {
        let day = today();
        let rolled = !self.day.is_empty() && self.day != day;
        let due = self.flushed.is_none_or(|at| at.elapsed() >= USAGE_EVERY);
        if force || rolled || due {
            self.flushed = Some(Instant::now());
            let at = if self.day.is_empty() {
                day.clone()
            } else {
                self.day.clone()
            };
            let counted = self.counted();
            if !counted.is_empty() {
                match usage::add(&at, &boot_id(), &counted) {
                    Ok(()) => self.pending = (0, 0),
                    Err(error) => warn!("{error}"),
                }
            }
            let since = Local::now()
                .date_naive()
                .checked_sub_days(Days::new(usage::DAYS as u64 - 1))
                .map(|since| since.format("%Y-%m-%d").to_string())
                .unwrap_or_default();
            match usage::read(&since) {
                Ok(stored) => self.stored = stored,
                Err(error) => debug!("{error}"),
            }
            self.day = day;
        }
        let today = Local::now().date_naive();
        let mut days = Vec::new();
        for back in (0..usage::DAYS).rev() {
            let Some(date) = today.checked_sub_days(Days::new(back as u64)) else {
                continue;
            };
            let key = date.format("%Y-%m-%d").to_string();
            let (rx, tx) = self
                .stored
                .iter()
                .find(|(day, _, _)| *day == key)
                .map_or((0, 0), |(_, rx, tx)| (*rx, *tx));
            let (rx, tx) = if back == 0 {
                (rx + self.pending.0, tx + self.pending.1)
            } else {
                (rx, tx)
            };
            let label = if back == 0 {
                "Today".to_owned()
            } else {
                date.format("%a").to_string()
            };
            if back == 0 {
                self.state.usage.today_rx = rx;
                self.state.usage.today_tx = tx;
            }
            days.push((label, rx + tx));
        }
        self.state.usage.days = days;
    }
}
