use super::bus::{PATH, PLAYER};
use super::model::{Players, Repeat, Track};
use super::selection::Following;
use crate::dbus::uncached;
use tracing::{debug, warn};
use zbus::{Connection, ObjectPath, OwnedObjectPath, block_on};

#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    PlayPause,
    Next,
    Previous,
    Seek(f64),
    Shuffle(bool),
    Repeat(Repeat),
    /// Follows the player on this bus name until another starts playing.
    Follow(String),
    /// Plays the stopped player on this bus name again, and follows it.
    Resume(String),
}

fn proxy(connection: &Connection, player: &str) -> Option<zbus::Proxy<'static>> {
    block_on(uncached(connection, player.to_owned(), PATH, PLAYER)).ok()
}

fn control(connection: &Connection, track: &Track, control: &Control) {
    let Some(proxy) = proxy(connection, &track.player) else {
        return;
    };
    debug!(player = track.identity, ?control, "media control");
    let sent = match control {
        Control::PlayPause => block_on(proxy.call_method("PlayPause", &())).map(drop),
        Control::Next => block_on(proxy.call_method("Next", &())).map(drop),
        Control::Previous => block_on(proxy.call_method("Previous", &())).map(drop),
        Control::Seek(seconds) => {
            let Some(id) = track
                .track_id
                .as_deref()
                .and_then(|id| ObjectPath::try_from(id).ok())
            else {
                return;
            };
            block_on(proxy.call_method(
                "SetPosition",
                &(OwnedObjectPath::from(id), (seconds * 1e6) as i64),
            ))
            .map(drop)
        }
        Control::Shuffle(on) => {
            block_on(proxy.set_property("Shuffle", *on)).map_err(zbus::Error::from)
        }
        Control::Repeat(repeat) => {
            block_on(proxy.set_property("LoopStatus", repeat.word())).map_err(zbus::Error::from)
        }
        Control::Follow(_) | Control::Resume(_) => return,
    };
    if let Err(error) = sent {
        warn!(
            player = track.identity,
            ?control,
            "media control failed: {error}"
        );
    }
}

/// Carries out `command` on what `players` follows, or changes which one it follows.
pub(super) fn obey(
    connection: &Connection,
    players: &Players,
    following: &mut Following,
    command: Control,
) {
    match command {
        Control::Follow(player) => following.picked = Some(player),
        Control::Resume(player) => {
            if let Some(proxy) = proxy(connection, &player)
                && let Err(error) = block_on(proxy.call_method("Play", &()))
            {
                warn!(player, "cannot play again: {error}");
            }
            following.picked = Some(player);
        }
        command => {
            if let Some(track) = players.current() {
                control(connection, track, &command);
            }
        }
    }
}
