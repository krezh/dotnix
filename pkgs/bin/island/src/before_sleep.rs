//! Locks the screen before the machine sleeps, however it was told to. logind waits for whoever
//! holds it back, for as long as it allows, and the hold is let go once the lock started for this
//! sleep says the screen is safely locked. Where a lock was running already, it ends without
//! saying so, and that lock, which held the machine back before it could be found, does so
//! until it is safe.

use std::{
    io::{BufRead, BufReader},
    process::ExitStatus,
};

use futures::{
    StreamExt,
    channel::{
        mpsc::{UnboundedSender, unbounded},
        oneshot,
    },
    stream,
};
use tracing::{debug, info, warn};
use zbus::{Connection, block_on};

use crate::{
    lock, profile,
    resume::{hold_sleep, sleeps},
    supervisor::{self, Ended},
};

enum Event {
    /// The machine is about to sleep, or has woken.
    Sleep(bool),
    /// The lock started for this sleep is safe, or ended.
    Safe(u64),
    /// Its [`Guard`] is gone.
    Dropped,
}

const WHY: &str = "Locks the screen";

/// Locks the screen for sleep number `sleep`, saying so through `safe`.
fn lock_screen(sleep: u64, safe: UnboundedSender<Event>) {
    let mut child = match lock::start_hidden() {
        Ok(child) => child,
        Err(error) => {
            warn!("cannot lock the screen before sleep: {error}");
            let _ = safe.unbounded_send(Event::Safe(sleep));
            return;
        }
    };
    supervisor::spawn("island-before-sleep-lock", move || {
        let mut told = false;
        if let Some(output) = child.stdout.take() {
            let mut lines = BufReader::new(output).lines().map_while(Result::ok);
            if lines.by_ref().any(|line| line == lock::SAFE) {
                told = true;
                let _ = safe.unbounded_send(Event::Safe(sleep));
            }
            lines.for_each(drop);
        }
        let ended = child.wait();
        // Ending well without saying so is where another lock was there already.
        if !told && ended.as_ref().is_ok_and(ExitStatus::success) {
            let _ = safe.unbounded_send(Event::Safe(sleep));
        }
        ended
    });
}

/// Returns once the other end of `dropped` is gone, letting go of the hold.
async fn follow(dropped: &mut oneshot::Receiver<()>) -> zbus::Result<()> {
    let connection = Connection::system().await?;
    let sleeps = sleeps(&connection).await?.map(Event::Sleep);
    let (said, safe) = unbounded();
    let dropped = stream::once(dropped).map(|_| Event::Dropped);
    let mut events = stream::select(stream::select(Box::pin(sleeps), safe), Box::pin(dropped));
    let mut held = Some(hold_sleep(&connection, WHY).await?);
    let mut sleep = 0_u64;
    let mut sleeping = false;
    while let Some(event) = events.next().await {
        match event {
            Event::Sleep(true) => {
                sleeping = true;
                sleep += 1;
                lock_screen(sleep, said.clone());
            }
            Event::Sleep(false) => {
                debug!("the machine woke");
                sleeping = false;
                held = Some(hold_sleep(&connection, WHY).await?);
            }
            Event::Safe(which) if sleeping && which == sleep && held.is_some() => {
                info!("the screen is locked, the machine may sleep");
                held = None;
            }
            Event::Safe(_) => {}
            Event::Dropped => return Ok(()),
        }
    }
    Ok(())
}

/// Locks the screen before each sleep until dropped.
pub struct Guard {
    _held: oneshot::Sender<()>,
}

/// None in a preview, which leaves it to the real island.
pub fn start() -> Option<Guard> {
    if profile::preview() {
        return None;
    }
    let (held, mut dropped) = oneshot::channel();
    let started = supervisor::supervise("before-sleep", move || {
        let gone = |dropped: &mut oneshot::Receiver<()>| dropped.try_recv().is_err();
        if gone(&mut dropped) {
            return Ended::Unwanted;
        }
        match block_on(follow(&mut dropped)) {
            _ if gone(&mut dropped) => Ended::Unwanted,
            Ok(()) => Ended::Lost,
            Err(error) => Ended::Failed(format!("cannot lock before sleep: {error}")),
        }
    });
    match started {
        Ok(()) => Some(Guard { _held: held }),
        Err(error) => {
            warn!("the screen will not lock before sleep: {error}");
            None
        }
    }
}
