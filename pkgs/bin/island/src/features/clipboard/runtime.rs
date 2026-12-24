use std::sync::mpsc::{self, Sender};

use tracing::error;

use super::{settings::Settings, state::State, watch};
use crate::{
    features::{Current, Feed},
    wake::{self, Waker},
};

#[derive(Clone)]
pub(super) enum Request {
    Select {
        id: i64,
        paste: bool,
    },
    Delete(i64),
    Pin {
        id: i64,
        pinned: bool,
    },
    /// Keeps what is pinned.
    Clear,
    /// The settings changed, so fewer may be kept.
    Reloaded,
}

#[derive(Clone)]
pub struct Clipboard {
    requests: Sender<Request>,
    /// The worker waits on Wayland, so requests must wake it.
    wake: Option<Waker>,
    settings: Current<Settings>,
}

impl Clipboard {
    pub(super) fn reload(&self, settings: Option<&toml::Value>) {
        self.settings.set(settings);
        self.request(Request::Reloaded);
    }

    pub(super) fn request(&self, request: Request) {
        if self.requests.send(request).is_ok()
            && let Some(wake) = &self.wake
        {
            wake.wake();
        }
    }
}

pub(super) fn start(feed: Feed<State>) -> Clipboard {
    let settings: Current<Settings> = feed.current();
    let latest = settings.clone();
    let (requests, incoming) = mpsc::channel();
    let wake = match wake::pair() {
        Ok((waker, woken)) => {
            let own = waker.clone();
            feed.supervise(move |feed| watch::run(feed, &incoming, (&woken, &own), &latest));
            Some(waker)
        }
        Err(error) => {
            error!("cannot start the clipboard worker: {error}");
            None
        }
    };
    Clipboard {
        requests,
        wake,
        settings,
    }
}
