//! Holds the machine back from sleeping until the screen is safely locked: locked, and past the
//! grace in which any key or movement still takes it back. Sleep asked for meanwhile ends the
//! grace, as the machine would otherwise wake with the lock still open to anyone.

use std::{os::fd::OwnedFd, pin::pin, sync::mpsc, thread, time::Duration};

use futures::{
    StreamExt,
    channel::{mpsc::UnboundedSender, oneshot},
    future::{Either, select},
};
use tracing::{debug, warn};
use zbus::{Connection, block_on};

use super::news::News;
use crate::{resume, supervisor};

const HELD_WITHIN: Duration = Duration::from_millis(500);

/// Holds the machine back from sleeping until the returned descriptor is dropped, taken before
/// this returns so that nothing after it can be overtaken by sleep, unless logind does not answer
/// or refuses, as it does once sleep is under way.
pub fn hold_now() -> Result<OwnedFd, String> {
    let (told, holding) = mpsc::channel();
    thread::spawn(move || {
        let held = block_on(async {
            let connection = Connection::system().await?;
            resume::hold_sleep(&connection, "Locks the screen safely").await
        });
        let _ = told.send(held.map_err(|error| error.to_string()));
    });
    holding
        .recv_timeout(HELD_WITHIN)
        .unwrap_or_else(|_| Err("logind does not answer".to_owned()))
}

/// Lets the machine sleep once released or dropped.
pub struct Hold(Option<oneshot::Sender<()>>);

impl Hold {
    pub fn take(news: UnboundedSender<News>) -> Self {
        let (release, released) = oneshot::channel();
        supervisor::spawn("island-lock-sleep", move || {
            if let Err(error) = block_on(keep(news, released)) {
                warn!("cannot hold sleep back until the screen is locked: {error}");
            }
        });
        Self(Some(release))
    }

    pub fn release(&mut self) {
        if let Some(release) = self.0.take() {
            let _ = release.send(());
        }
    }
}

async fn keep(news: UnboundedSender<News>, released: oneshot::Receiver<()>) -> zbus::Result<()> {
    let connection = Connection::system().await?;
    let mut sleeps = pin!(resume::sleeps(&connection).await?);
    let held = resume::hold_sleep(&connection, "Locks the screen safely").await;
    let asleep = resume::falling_asleep(&connection).await.unwrap_or(false);
    if asleep {
        let _ = news.unbounded_send(News::Sleeping);
    }
    let _held = match held {
        Ok(held) => Some(held),
        Err(error) if asleep => {
            debug!("sleep is already under way, so it is not held back: {error}");
            None
        }
        Err(error) => {
            warn!("cannot hold sleep back until the screen is locked: {error}");
            None
        }
    };
    let mut released = released;
    loop {
        match select(&mut released, sleeps.next()).await {
            Either::Left(_) | Either::Right((None, _)) => break,
            Either::Right((Some(true), _)) => {
                debug!("the machine is going to sleep, so the lock can no longer be taken back");
                if news.unbounded_send(News::Sleeping).is_err() {
                    break;
                }
            }
            Either::Right((Some(false), _)) => {}
        }
    }
    Ok(())
}
