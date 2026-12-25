use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    time::Instant,
};

use super::{
    Event, State,
    chime::Sound,
    history::{self, Write},
    lock,
    notification::{Notification, Reason, Signal, release_id},
    server,
    settings::Settings,
    speaker,
};
use crate::{
    features::{
        Current, Feed,
        notice::{self, Origin, Post, Reply},
    },
    supervisor::Ended,
};

pub struct Notifications {
    pub(super) feed: Feed<State, Event>,
    /// The truth the published state copies.
    pub(super) store: RefCell<State>,
    pub(super) signals: Sender<Signal>,
    pub(super) history: Sender<Write>,
    pub(super) chimes: Sender<speaker::Request>,
    pub(super) settings: Current<Settings>,
    /// Those features posted that island still has, by id.
    pub(super) posted: RefCell<HashMap<u32, Origin>>,
}

impl Notifications {
    pub(super) fn start(feed: Feed<State, Event>) -> Self {
        let settings: Current<Settings> = feed.current();
        let (signals, outgoing) = mpsc::channel();
        feed.clone()
            .supervise(move |feed| server::serve(feed, &outgoing));
        feed.clone().supervise(lock::follow);
        if let Some(posts) = notice::take() {
            feed.clone().supervise(move |feed| deliver(feed, &posts));
        }
        let (history, writes) = mpsc::channel();
        let latest = settings.clone();
        feed.clone()
            .supervise(move |feed| history::work(feed, &writes, latest.get().history_days));
        let (chimes, asked) = mpsc::channel();
        feed.clone().supervise(move |_| speaker::work(&asked));
        let private = settings.get().privacy.private;
        let sound = settings.get().chime.sound;
        let notifications = Self {
            feed,
            store: RefCell::default(),
            signals,
            history,
            chimes,
            settings,
            posted: RefCell::default(),
        };
        notifications.change(|store| {
            store.private = private;
            store.chime = sound;
        });
        notifications
    }

    /// Whether they are private and the chime, as set since, stay unless the config changes that
    /// very setting.
    pub(super) fn reload(&self, section: Option<&toml::Value>) {
        let before = self.settings.get();
        self.settings.set(section);
        let settings = self.settings.get();
        let days = settings.history_days;
        if days != before.history_days {
            let _ = self.history.send(Write::Age(days));
        }
        let private = settings.privacy.private;
        self.change(|store| {
            if private != before.privacy.private {
                store.private = private;
            }
            if settings.chime.sound != before.chime.sound {
                store.chime = settings.chime.sound;
            }
            Arc::make_mut(&mut store.history)
                .retain(|kept| !history::aged(kept.notification.received, days));
        });
    }

    pub(super) fn change(&self, change: impl FnOnce(&mut State)) {
        let mut store = self.store.borrow_mut();
        change(&mut store);
        store.version += 1;
        self.feed.publish(store.clone());
    }

    /// Plays the chosen sound; `picked` when the user just chose it.
    pub(super) fn chime(&self, picked: bool) {
        let sound = self.store.borrow().chime;
        if sound == Sound::Off {
            return;
        }
        let _ = self.chimes.send(speaker::Request {
            sound,
            volume: f32::from(self.settings.get().chime.volume.min(100)) / 100.0,
            picked,
            at: Instant::now(),
        });
    }

    /// To its app over D-Bus, or to the feature that posted it.
    pub(super) fn signal(&self, signal: Signal) {
        let id = match &signal {
            Signal::Closed(id, _) | Signal::Action(id, _) => *id,
        };
        if matches!(signal, Signal::Closed(..)) {
            release_id(id);
        }
        let Some(origin) = self.posted.borrow().get(&id).cloned() else {
            let _ = self.signals.send(signal);
            return;
        };
        match signal {
            Signal::Action(_, action) => {
                notice::reply(&origin.feature, Reply::Action(origin.key, action));
            }
            Signal::Closed(_, reason) => {
                self.posted.borrow_mut().remove(&id);
                if reason == Reason::Dismissed {
                    notice::reply(&origin.feature, Reply::Dismissed(origin.key));
                }
            }
        }
    }

    /// The id the one `feature` posted under `key` has.
    pub(super) fn posted_id(&self, feature: &str, key: &str) -> Option<u32> {
        self.posted
            .borrow()
            .iter()
            .find(|(_, origin)| origin.feature == feature && origin.key == key)
            .map(|(id, _)| *id)
    }

    pub(super) fn hidden(&self, state: &State, notification: &Notification) -> bool {
        let settings = self.settings.get();
        let app = notification.app.to_lowercase();
        state.private
            || (settings.privacy.hide_on_lock && state.locked)
            || settings
                .privacy
                .private_apps
                .iter()
                .any(|private| private.to_lowercase() == app)
    }
}

fn deliver(feed: &Feed<State, Event>, posts: &Receiver<Post>) -> Ended {
    for post in posts {
        if !feed.send(Event::Posted(post)) {
            break;
        }
    }
    Ended::Unwanted
}
