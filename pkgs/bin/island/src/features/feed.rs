//! How a feature's worker reaches the islands: its state, live levels, events, panel readings and
//! settings.

use std::{
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::Duration,
};

use futures::channel::mpsc::UnboundedSender;
use serde::de::DeserializeOwned;
use tracing::error;

use super::{Current, settings_of};
use crate::{
    supervisor::{self, Ended},
    sync::Watchers,
};

pub struct Feed<S, E = ()> {
    pub(super) name: &'static str,
    pub(super) sender: UnboundedSender<S>,
    pub(super) live: Option<UnboundedSender<Vec<f32>>>,
    /// Held while something shows its live levels.
    pub(super) live_wanted: Watchers,
    pub(super) events: Option<UnboundedSender<E>>,
    pub(super) moved: Option<UnboundedSender<()>>,
    pub(super) settings: Option<toml::Value>,
}

impl<S, E> Clone for Feed<S, E> {
    fn clone(&self) -> Self {
        Self {
            name: self.name,
            sender: self.sender.clone(),
            live: self.live.clone(),
            live_wanted: self.live_wanted.clone(),
            events: self.events.clone(),
            moved: self.moved.clone(),
            settings: self.settings.clone(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Refreshed<T> {
    pub value: T,
    /// A fresh reading asked for is on its way, so the widget can show it is busy.
    pub refreshing: bool,
}

/// Either way a polling worker reads again at once.
pub enum Wake {
    /// The widget shows it is busy until the reading arrives.
    Asked,
    /// The interval changed.
    Retimed,
}

/// What is wrong comes with where it is, such as ``in `calendars[2].color` ``, counted from 0.
pub fn parse_settings<T: DeserializeOwned>(settings: &toml::Value) -> Result<T, String> {
    serde_path_to_error::deserialize(settings.clone()).map_err(|error| {
        let message = error.inner().message();
        if error.path().iter().next().is_none() {
            return message.to_owned();
        }
        format!("{message}\nin `{}`", error.path())
    })
}

impl<S: Send + 'static, E: Send + 'static> Feed<S, E> {
    pub(crate) fn new(name: &'static str, sender: UnboundedSender<S>) -> Self {
        Self {
            name,
            sender,
            live: None,
            live_wanted: Watchers::default(),
            events: None,
            moved: None,
            settings: None,
        }
    }

    pub fn publish(&self, state: S) -> bool {
        self.sender.unbounded_send(state).is_ok()
    }

    pub fn send(&self, event: E) -> bool {
        self.events
            .as_ref()
            .is_some_and(|events| events.unbounded_send(event).is_ok())
    }

    /// Its settings as it starts; [`Feature::reload`](super::Feature::reload) hears of later ones.
    pub fn settings<T: DeserializeOwned + Default>(&self) -> T {
        settings_of(self.settings.as_ref())
    }

    /// [`Feed::settings`], to change as the config is read again.
    pub fn current<T: DeserializeOwned + Default>(&self) -> Current<T> {
        Current::new(self.settings())
    }

    /// What wants its live levels, which can change as island runs.
    pub fn live_wanted(&self) -> &Watchers {
        &self.live_wanted
    }

    pub fn wants_live(&self) -> bool {
        self.live_wanted.watching()
    }

    pub fn publish_live(&self, levels: Vec<f32>) -> bool {
        self.live
            .as_ref()
            .is_some_and(|live| live.unbounded_send(levels).is_ok())
    }

    /// What its panel shows moved without new state, such as levels measured only for the panel,
    /// so the panel is drawn again as each reading arrives rather than on a timer of its own.
    pub fn panel_moved(&self) -> bool {
        self.moved
            .as_ref()
            .is_some_and(|moved| moved.unbounded_send(()).is_ok())
    }

    pub fn supervise(self, mut run: impl FnMut(&Feed<S, E>) -> Ended + Send + 'static) {
        let name = self.name;
        if let Err(error) = supervisor::supervise(name, move || run(&self)) {
            error!(feature = name, "cannot start the worker: {error}");
        }
    }
}

impl<T: Clone + PartialEq + Send + 'static, E: Send + 'static> Feed<Refreshed<T>, E> {
    /// Reads every `interval` and when woken, publishing what changed or was asked for. `report`
    /// sees each change.
    pub fn poll(
        &self,
        wakes: &Receiver<Wake>,
        interval: impl Fn() -> Duration,
        read: impl Fn() -> T,
        report: impl Fn(&T),
    ) -> Ended {
        let mut last: Option<T> = None;
        let mut asked = false;
        loop {
            if asked
                && let Some(value) = last.clone()
                && !self.publish(Refreshed {
                    value,
                    refreshing: true,
                })
            {
                return Ended::Unwanted;
            }
            let reading = read();
            let changed = last.as_ref() != Some(&reading);
            if changed {
                report(&reading);
            }
            if asked || changed {
                last = Some(reading.clone());
                if !self.publish(Refreshed {
                    value: reading,
                    refreshing: false,
                }) {
                    return Ended::Unwanted;
                }
            }
            asked = match wakes.recv_timeout(interval()) {
                Ok(Wake::Asked) => true,
                Ok(Wake::Retimed) | Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => return Ended::Unwanted,
            };
        }
    }
}

#[cfg(test)]
#[path = "feed_test.rs"]
mod tests;
