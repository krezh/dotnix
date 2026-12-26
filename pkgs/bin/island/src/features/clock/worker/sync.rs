use super::super::fetch::Failure;
use super::super::store;
use super::calendar::Worker;
use super::message::Message;
use super::source::{Outcome, retrieve};
use super::tracked::{QUIET, Tracked};
use crate::supervisor;
use crate::time;
use std::panic;
use std::time::{Duration, Instant};
use tracing::{debug, warn};

/// The first retry after a calendar fails, doubling each time it fails again.
const RETRY: Duration = Duration::from_secs(60);
const RETRY_FILE: Duration = Duration::from_secs(2);

fn backoff(first: Duration, failures: u32) -> Duration {
    first.saturating_mul(1 << failures.saturating_sub(1).min(10))
}

impl Worker<'_> {
    pub(super) fn start_due(&mut self) {
        let now = Instant::now();
        for each in &mut self.tracked {
            if each.fetching || each.next > now {
                continue;
            }
            each.fetching = true;
            each.touched = false;
            each.generation += 1;
            // Before it is read, so no change is missed.
            each.listen(self.sender);
            let (key, generation, link) = (each.key.clone(), each.generation, each.link.clone());
            let (login, etag, modified) =
                (each.login.clone(), each.etag.clone(), each.modified.clone());
            let sender = self.sender.clone();
            supervisor::spawn("island-calendar-fetch", move || {
                let outcome = panic::catch_unwind(|| {
                    retrieve(&link, login.as_ref(), etag.as_deref(), modified.as_deref())
                })
                .unwrap_or_else(|_| {
                    Outcome::Unreadable("cannot read the calendar: island stopped on it".to_owned())
                });
                let _ = sender.send(Message::Fetched {
                    key,
                    generation,
                    outcome,
                });
            });
        }
    }

    pub(super) fn fetched(&mut self, key: &str, generation: u64, outcome: Outcome) {
        let Some(each) = self
            .tracked
            .iter_mut()
            .find(|each| each.key == key && each.generation == generation)
        else {
            return;
        };
        each.fetching = false;
        let now = Instant::now();
        let failed = |each: &mut Tracked, error: String, unreachable: bool, retry: Duration| {
            each.failures += 1;
            each.error = Some(error);
            each.unreachable = unreachable;
            // What was watched may be gone, and another in its place later.
            each.watching = None;
            each.next = now + backoff(retry, each.failures).min(each.every);
        };
        match outcome {
            Outcome::Changed(parsed) => {
                debug!(
                    calendar = each.name,
                    events = parsed.occurrences.len(),
                    "fetched the calendar"
                );
                each.take(parsed, now);
            }
            Outcome::Unchanged { etag, modified } => {
                let synced = time::now();
                if let Err(error) = store::touch(&each.key, synced) {
                    warn!("{error}");
                }
                each.etag = etag.or(each.etag.take());
                each.modified = modified.or(each.modified.take());
                each.succeeded(now);
            }
            Outcome::Failed(Failure::Unreachable(words)) => {
                debug!(calendar = each.name, "cannot reach the calendar: {words}");
                let error = format!("cannot reach: {}", each.host);
                failed(each, error, true, RETRY);
            }
            Outcome::Failed(Failure::Refused(words)) => {
                warn!(calendar = each.name, "cannot fetch the calendar: {words}");
                failed(each, format!("cannot fetch: {words}"), false, RETRY);
            }
            Outcome::Unreadable(error) => {
                if each.failures == 1 {
                    warn!(calendar = each.name, "{error}");
                } else {
                    debug!(calendar = each.name, "{error}");
                }
                failed(each, error, false, RETRY_FILE);
            }
        }
    }

    pub(super) fn sync_now(&mut self) {
        let now = Instant::now();
        for each in &mut self.tracked {
            each.next = now;
        }
    }

    pub(super) fn sync_unreachable(&mut self) {
        let now = Instant::now();
        for each in self.tracked.iter_mut().filter(|each| each.unreachable) {
            each.failures = 0;
            each.next = now;
        }
    }

    pub(super) fn touched(&mut self, key: &str) {
        if let Some(each) = self.tracked.iter_mut().find(|each| each.key == key) {
            each.touched = true;
            each.next = each.next.min(Instant::now() + QUIET);
        }
    }

    pub(super) fn next_fetch(&self) -> Option<Instant> {
        self.tracked
            .iter()
            .filter(|each| !each.fetching)
            .map(|each| each.next)
            .min()
    }
}

#[cfg(test)]
#[path = "sync_test.rs"]
mod tests;
