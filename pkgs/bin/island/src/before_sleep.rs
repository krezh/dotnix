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
    channel::mpsc::{UnboundedSender, unbounded},
    stream,
};
use tracing::{debug, info, warn};
use zbus::{Connection, block_on};

use crate::{
    lock,
    resume::{hold_sleep, sleeps},
    supervisor::{self, Ended},
};

enum Event {
    /// The machine is about to sleep, or has woken.
    Sleep(bool),
    /// The lock started for this sleep is safe, or ended.
    Safe(u64),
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

async fn follow() -> zbus::Result<()> {
    let connection = Connection::system().await?;
    let sleeps = sleeps(&connection).await?.map(Event::Sleep);
    let (said, safe) = unbounded();
    let mut events = stream::select(Box::pin(sleeps), safe);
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
        }
    }
    Ok(())
}

pub fn start() {
    let started = supervisor::supervise("before-sleep", || match block_on(follow()) {
        Ok(()) => Ended::Lost,
        Err(error) => Ended::Failed(format!("cannot lock before sleep: {error}")),
    });
    if let Err(error) = started {
        warn!("the screen will not lock before sleep: {error}");
    }
}
