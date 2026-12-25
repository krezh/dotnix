use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, LazyLock, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
    },
};

use tracing::{Event, Subscriber, info, warn};
use tracing_subscriber::{EnvFilter, Layer, Registry, layer::Context, reload};

use crate::sync::lock;

use super::{
    entry::{Entry, entry},
    filter::{DEFAULT, Spec},
    shared,
    wire::{Home, Levels},
};

const BACKLOG: usize = 1000;
const CLIENT_QUEUE: usize = 1024;

pub struct Filters {
    pub streamed: reload::Handle<EnvFilter, Registry>,
    pub written: reload::Handle<EnvFilter, Registry>,
    pub journal: bool,
}

pub static FILTERS: OnceLock<Filters> = OnceLock::new();

#[derive(Default)]
pub struct Hub {
    backlog: Mutex<VecDeque<Arc<Entry>>>,
    clients: Mutex<HashMap<u64, SyncSender<Arc<Entry>>>>,
    levels: Mutex<Levels>,
    raised: Mutex<HashMap<u64, Spec>>,
    shares: AtomicBool,
}

pub static HUB: LazyLock<Hub> = LazyLock::new(Hub::default);

impl Hub {
    pub fn publish(&self, entry: Entry) {
        let entry = Arc::new(entry);
        let mut backlog = lock(&self.backlog);
        if backlog.len() == BACKLOG {
            backlog.pop_front();
        }
        backlog.push_back(entry.clone());
        lock(&self.clients).retain(|_, client| client.try_send(entry.clone()).is_ok());
    }

    pub fn subscribe(
        &self,
        client: u64,
        recent: bool,
        follow: bool,
    ) -> (Vec<Arc<Entry>>, Option<mpsc::Receiver<Arc<Entry>>>) {
        let backlog = lock(&self.backlog);
        let receiver = follow.then(|| {
            let (sender, receiver) = mpsc::sync_channel(CLIENT_QUEUE);
            lock(&self.clients).insert(client, sender);
            receiver
        });
        let recent = if recent {
            backlog.iter().cloned().collect()
        } else {
            Vec::new()
        };
        (recent, receiver)
    }

    #[cfg(test)]
    pub fn has(&self, client: u64) -> bool {
        lock(&self.clients).contains_key(&client)
    }

    pub fn levels(&self) -> Levels {
        lock(&self.levels).clone()
    }

    pub fn begin(&self, spec: &str, home: Home) {
        *lock(&self.levels) = Levels {
            now: spec.to_owned(),
            usual: spec.to_owned(),
            home,
        };
    }

    fn apply(&self) -> Result<(), String> {
        let levels = lock(&self.levels);
        let raised = lock(&self.raised);
        apply_locked(&levels.now, &raised, self.shares.load(Ordering::Relaxed))
    }

    pub fn share(&self) {
        self.shares.store(true, Ordering::Relaxed);
        if let Err(error) = self.apply() {
            warn!("cannot apply the log level: {error}");
        }
    }

    pub fn set(&self, spec: &str) -> Result<(), String> {
        if spec.split(',').all(|part| part.trim().is_empty()) {
            return Err("no log level given".to_owned());
        }
        {
            let mut levels = lock(&self.levels);
            let raised = lock(&self.raised);
            apply_locked(spec, &raised, self.shares.load(Ordering::Relaxed))?;
            spec.clone_into(&mut levels.now);
        }
        info!(spec, "log filter changed");
        Ok(())
    }

    pub fn follow(&self, spec: &Spec) {
        let Some(filters) = FILTERS.get() else {
            return;
        };
        let reloaded = spec.filter().and_then(|filter| {
            filters
                .written
                .reload(filter)
                .map_err(|error| error.to_string())
        });
        if let Err(error) = reloaded {
            warn!("cannot log what island does: {error}");
        }
    }

    pub fn reset(&self) -> Result<(), String> {
        let usual = self.levels().usual;
        self.set(&usual)
    }

    pub fn raise(&self, client: u64, spec: Spec) {
        if spec.is_empty() {
            return;
        }
        if let Err(error) = spec.filter() {
            warn!("cannot raise the log level: {error}");
            return;
        }
        let applied = {
            let levels = lock(&self.levels);
            let mut raised = lock(&self.raised);
            let before = raised.insert(client, spec);
            let applied = apply_locked(&levels.now, &raised, self.shares.load(Ordering::Relaxed));
            if applied.is_err() {
                match before {
                    Some(previous) => {
                        raised.insert(client, previous);
                    }
                    None => {
                        raised.remove(&client);
                    }
                }
            }
            applied
        };
        if let Err(error) = applied {
            warn!("cannot raise the log level: {error}");
        }
    }

    pub fn release(&self, client: u64) {
        lock(&self.clients).remove(&client);
        let raised = lock(&self.raised).remove(&client).is_some();
        if raised && let Err(error) = self.apply() {
            warn!("cannot restore the log level: {error}");
        }
    }
}

pub struct Rolling;

impl<S: Subscriber> Layer<S> for Rolling {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        HUB.publish(entry(event));
    }
}

fn apply_locked(now: &str, raised: &HashMap<u64, Spec>, shares: bool) -> Result<(), String> {
    let spec = Spec::parse(now)?;
    let written = spec.filter()?;
    let streaming = spec.raised(raised.values());
    let streamed = streaming.filter()?;
    let filters = FILTERS.get().ok_or("logging is not running")?;
    filters
        .written
        .reload(written)
        .and_then(|()| filters.streamed.reload(streamed))
        .map_err(|error| error.to_string())?;
    if shares {
        shared::write(&streaming);
    }
    Ok(())
}

pub fn configure(spec: &str) -> Result<(), String> {
    let spec = if spec.trim().is_empty() {
        DEFAULT
    } else {
        spec
    };
    HUB.set(spec)?;
    HUB.begin(spec, Home::Config);
    Ok(())
}

#[cfg(test)]
#[path = "hub_test.rs"]
mod tests;
