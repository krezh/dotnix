//! Whether NetworkManager says there is a network, so what needs one waits for it quietly and
//! tries again as soon as it is back. Without NetworkManager there always is.

use std::sync::{
    Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use futures::StreamExt;
use tracing::{debug, info};
use zbus::{Connection, MatchRule, MessageStream, block_on, message::Type};

use crate::{dbus::uncached, supervisor};

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const UNKNOWN: u32 = 0;
const CONNECTED_SITE: u32 = 60;

type Listener = Box<dyn FnMut() + Send>;

static ONLINE: AtomicBool = AtomicBool::new(true);
static STARTED: AtomicBool = AtomicBool::new(false);
static LISTENERS: Mutex<Vec<Listener>> = Mutex::new(Vec::new());

pub fn now() -> bool {
    ONLINE.load(Ordering::Relaxed)
}

const fn reaches(state: u32) -> bool {
    state == UNKNOWN || state >= CONNECTED_SITE
}

const fn better(before: u32, state: u32) -> bool {
    before != UNKNOWN && state >= CONNECTED_SITE && state > before
}

fn heard(before: u32, state: u32) {
    let online = reaches(state);
    if ONLINE.swap(online, Ordering::Relaxed) != online {
        if online {
            info!("the network is back");
        } else {
            info!("there is no network");
        }
    }
    if better(before, state) {
        for listener in LISTENERS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter_mut()
        {
            listener();
        }
    }
}

async fn follow() -> zbus::Result<()> {
    let connection = Connection::system().await?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(NM)
        .interface(NM)
        .member("StateChanged")
        .path(NM_PATH)
        .build()?;
    let mut changes = MessageStream::for_match_rule(rule, &connection, None).await?;
    let mut state = uncached(&connection, NM, NM_PATH, NM)
        .await?
        .get_property::<u32>("State")
        .await
        .unwrap_or(UNKNOWN);
    heard(UNKNOWN, state);
    while let Some(change) = changes.next().await {
        let Some(next) = change
            .ok()
            .and_then(|change| change.body().deserialize::<u32>().ok())
        else {
            continue;
        };
        debug!(state = next, "the network changed");
        heard(state, next);
        state = next;
    }
    Ok(())
}

/// Calls `back` each time the network comes back.
pub fn listen(back: impl FnMut() + Send + 'static) {
    LISTENERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(Box::new(back));
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }
    supervisor::spawn("island-online", || {
        if let Err(error) = block_on(follow()) {
            debug!("cannot hear whether there is a network: {error}");
        }
        ONLINE.store(true, Ordering::Relaxed);
    });
}

#[cfg(test)]
#[path = "online_test.rs"]
mod tests;
