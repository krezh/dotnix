//! Runs the plan: hears what happens, and does what it says.

use std::{io, process::Child, sync::mpsc, time::Duration};

use tracing::{info, warn};
use zbus::Connection;

use super::{
    bus, held,
    plan::{Do, Plan},
    settings::Settings,
    state::State,
    step::Step,
    system,
    watch::{self, Order, Watcher},
};
use crate::{compositor, features::Feed, lock, screensaver, supervisor};

fn reap(what: &str, started: io::Result<Child>) {
    match started {
        Ok(mut child) => supervisor::spawn("island-idle-reap", move || child.wait()),
        Err(error) => warn!("cannot start the {what}: {error}"),
    }
}

fn screens(on: bool) {
    let state = if on { "on" } else { "off" };
    match compositor::backend() {
        Some(backend) => {
            if let Err(error) = backend.power_screens(on) {
                warn!("{error}");
            }
        }
        None => warn!("no compositor to turn the screens {state}"),
    }
}

fn take(step: Step, grace: Duration) {
    info!(step = step.label(), "nothing was touched");
    match step {
        Step::Screensaver => reap("screensaver", screensaver::start()),
        Step::Lock => reap("lock", lock::start_idle(grace)),
        Step::ScreensOff => screens(false),
        Step::Suspend => system::suspend(),
    }
}

fn act(done: Do, watcher: &Watcher, grace: Duration) {
    match done {
        Do::Arm(steps) => watcher.order(Order::Arm(steps)),
        Do::Disarm => watcher.order(Order::Disarm),
        Do::Take(step) => take(step, grace),
        Do::Lock => reap("lock", lock::start_idle(Duration::ZERO)),
        Do::ScreensOn => {
            watcher.order(Order::StopTouch);
            screens(true);
        }
        Do::WatchTouch => watcher.order(Order::WatchTouch),
    }
}

/// Starts minding the session going idle; what it gives back answers apps for as long as it is kept.
pub fn start(feed: Feed<State>, settings: &Settings) -> Result<Connection, String> {
    let (heard, hearing) = mpsc::channel();
    let watcher = watch::start(heard.clone())?;
    let served = bus::serve(heard.clone())?;
    system::listen(&heard);
    held::listen(heard.clone());
    let steps = settings.steps();
    let grace = settings.grace();
    let unheard = served.unheard;
    supervisor::spawn("island-idle", move || {
        let mut plan = Plan::new(steps.clone());
        let state = |plan: &Plan| State {
            minding: true,
            steps: steps.clone(),
            grace,
            awake: plan.awake(),
            unheard: unheard.clone(),
        };
        let mut shown = state(&plan);
        if !feed.publish(shown.clone()) {
            return;
        }
        for done in plan.start() {
            act(done, &watcher, grace);
        }
        for heard in hearing {
            for done in plan.hear(heard) {
                act(done, &watcher, grace);
            }
            let now = state(&plan);
            if now != shown {
                if now.awake.is_empty() {
                    info!("nothing keeps the screen awake any more");
                }
                for awake in now
                    .awake
                    .iter()
                    .filter(|awake| !shown.awake.contains(awake))
                {
                    info!(who = awake.who, why = awake.why, "kept awake");
                }
                shown = now;
                if !feed.publish(shown.clone()) {
                    return;
                }
            }
        }
    });
    Ok(served.connection)
}
