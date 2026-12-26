use super::artwork::prune_art;
use super::bus::{listen, players};
use super::control::{Control, obey};
use super::model::Players;
use super::selection::Following;
use crate::dbus::session_with_timeout;
use crate::features::Feed;
use crate::supervisor::{self, Ended};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use tracing::{info, trace};
use zbus::{Connection, block_on};

const QUIET: Duration = Duration::from_millis(50);
const MAX_BATCH: Duration = Duration::from_secs(1);
pub(super) enum Event {
    Changed,
    Control(Control),
}

#[derive(Clone)]
pub struct Player {
    sender: Sender<Control>,
}

impl Player {
    pub fn send(&self, control: Control) {
        let _ = self.sender.send(control);
    }
}

fn worker(
    connection: &Connection,
    events: &Receiver<Event>,
    changed: &Sender<Event>,
    feed: &Feed<Players>,
) -> Ended {
    let mut following = Following::default();
    let mut last = players(connection, &mut following, changed);
    if !feed.publish(last.clone()) {
        return Ended::Unwanted;
    }
    let publish = |last: &mut Players, following: &mut Following| {
        let now = players(connection, following, changed);
        if now.same(last) {
            return true;
        }
        match (now.current(), last.current()) {
            (Some(new), old) if old.is_none_or(|old| old.player != new.player) => {
                info!(
                    player = new.identity,
                    bus = new.player,
                    "following a media player"
                );
            }
            (None, Some(old)) => info!(player = old.identity, "media player gone"),
            _ => {}
        }
        trace!(players = ?now, "players changed");
        *last = now.clone();
        feed.publish(now)
    };
    loop {
        match events.recv() {
            Ok(Event::Control(command)) => obey(connection, &last, &mut following, command),
            Ok(Event::Changed) => {
                let deadline = Instant::now() + MAX_BATCH;
                loop {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        break;
                    }
                    match events.recv_timeout(QUIET.min(left)) {
                        Ok(Event::Changed) => {}
                        Ok(Event::Control(command)) => {
                            obey(connection, &last, &mut following, command)
                        }
                        Err(_) => break,
                    }
                }
            }
            Err(_) => return Ended::Unwanted,
        }
        if !publish(&mut last, &mut following) {
            return Ended::Unwanted;
        }
    }
}

/// `None` without a session bus.
pub fn start(feed: Feed<Players>) -> Option<Player> {
    let connection = block_on(session_with_timeout()).ok()?;
    supervisor::spawn("island-media-art-prune", prune_art);
    let (events, receiver) = mpsc::channel();
    let (controls, control_receiver) = mpsc::channel::<Control>();
    listen(&connection, events.clone());
    supervisor::forward(
        "island-media-controls",
        control_receiver,
        events.clone(),
        Event::Control,
    );
    feed.supervise(move |feed| worker(&connection, &receiver, &events, feed));
    Some(Player { sender: controls })
}
