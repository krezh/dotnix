use std::{
    sync::{
        Arc, Mutex,
        mpsc::{self, SyncSender},
    },
    thread,
};

use tracing::warn;

use super::{
    entry,
    settings::{Settings, View},
    state::{Fault, State},
};
use crate::{compositor, features::Feed, supervisor::Ended, sync::lock};

#[derive(Clone)]
pub struct Keybinds {
    read: SyncSender<()>,
    /// The view last picked, kept between openings.
    view: Arc<Mutex<View>>,
}

pub(super) fn start(feed: Feed<State>) -> Keybinds {
    let settings: Settings = feed.settings();
    let (read, requests) = mpsc::sync_channel(1);
    feed.supervise(move |feed| {
        loop {
            if !feed.publish(read_binds()) {
                return Ended::Unwanted;
            }
            if requests.recv().is_err() {
                return Ended::Unwanted;
            }
        }
    });
    Keybinds {
        read,
        view: Arc::new(Mutex::new(settings.view)),
    }
}

/// umbriel says nothing when its config reloads, so they are read as the panel opens.
fn read_binds() -> State {
    let Some(backend) = compositor::backend() else {
        return State {
            fault: Some(Fault::Unsupported),
            ..State::default()
        };
    };
    match backend.keybinds() {
        Ok(binds) => State {
            entries: Arc::new(entry::entries(binds)),
            source: Some(backend.display_name()),
            fault: None,
        },
        Err(error) => State {
            source: Some(backend.display_name()),
            fault: Some(Fault::Unreadable(error)),
            ..State::default()
        },
    }
}

impl Keybinds {
    pub(super) fn reread(&self) {
        let _ = self.read.try_send(());
    }

    pub(super) fn view(&self) -> View {
        *lock(&self.view)
    }

    pub(super) fn pick_view(&self, view: View) {
        *lock(&self.view) = view;
    }

    /// Does what the keybind does, off the island's thread, as the compositor may be slow to
    /// answer.
    pub(super) fn run(&self, run: String) {
        thread::spawn(move || {
            let Some(backend) = compositor::backend() else {
                return;
            };
            if let Err(error) = backend.run_keybind(&run) {
                warn!("{error}");
            }
        });
    }
}
