use super::model::{Players, Repeat, Track};
use super::selection::Following;
use super::worker::Event;
use crate::dbus::{follow, uncached};
use futures::future::join;
use futures::future::{join_all, join4};
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::time::Instant;
use zbus::fdo::DBusProxy;
use zbus::message::Type;
use zbus::{Connection, MatchRule, OwnedVariant, Variant, block_on};

pub(super) const PREFIX: &str = "org.mpris.MediaPlayer2.";
pub(super) const PATH: &str = "/org/mpris/MediaPlayer2";
pub(super) const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

fn text(metadata: &HashMap<String, OwnedVariant>, key: &str) -> String {
    metadata
        .get(key)
        .and_then(|value| match &**value {
            Variant::Str(text) => Some(text.to_string()),
            Variant::Array(items) => {
                let joined: Vec<String> = items
                    .iter()
                    .filter_map(|item| match item {
                        Variant::Str(text) => Some(text.to_string()),
                        _ => None,
                    })
                    .collect();
                Some(joined.join(", "))
            }
            _ => None,
        })
        .unwrap_or_default()
}

fn micros(metadata: &HashMap<String, OwnedVariant>, key: &str) -> Option<f64> {
    metadata.get(key).and_then(|value| match &**value {
        Variant::I64(micros) => Some(*micros as f64 / 1e6),
        Variant::U64(micros) => Some(*micros as f64 / 1e6),
        _ => None,
    })
}

async fn read(connection: &Connection, player: &str) -> Option<Track> {
    let proxy = uncached(connection, player.to_owned(), PATH, PLAYER)
        .await
        .ok()?;
    let ((status, metadata, position, identity), (shuffle, repeat, can_next, can_previous)) = join(
        join4(
            proxy.get_property::<String>("PlaybackStatus"),
            proxy.get_property::<HashMap<String, OwnedVariant>>("Metadata"),
            proxy.get_property::<i64>("Position"),
            identity(connection, player),
        ),
        join4(
            proxy.get_property::<bool>("Shuffle"),
            proxy.get_property::<String>("LoopStatus"),
            proxy.get_property::<bool>("CanGoNext"),
            proxy.get_property::<bool>("CanGoPrevious"),
        ),
    )
    .await;
    let status = status.ok()?;
    let metadata = metadata.unwrap_or_default();
    let position = position.map_or(0.0, |micros| micros as f64 / 1e6);
    let identity = identity.unwrap_or_else(|| player.trim_start_matches(PREFIX).to_owned());
    let track_id = metadata
        .get("mpris:trackid")
        .and_then(|value| match &**value {
            Variant::ObjectPath(path) => Some(path.to_string()),
            Variant::Str(path) => Some(path.to_string()),
            _ => None,
        });
    let title = text(&metadata, "xesam:title");
    Some(Track {
        player: player.to_owned(),
        identity,
        stopped: status == "Stopped" || title.is_empty(),
        title,
        artist: text(&metadata, "xesam:artist"),
        album: text(&metadata, "xesam:album"),
        art: None,
        tint: None,
        art_url: Some(text(&metadata, "mpris:artUrl")).filter(|url| !url.is_empty()),
        length: micros(&metadata, "mpris:length").filter(|length| *length > 0.0),
        position,
        playing: status == "Playing",
        shuffle: shuffle.ok(),
        repeat: repeat.ok().as_deref().and_then(Repeat::read),
        can_next: can_next.unwrap_or(true),
        can_previous: can_previous.unwrap_or(true),
        read_at: Instant::now(),
        track_id,
    })
}

async fn identity(connection: &Connection, player: &str) -> Option<String> {
    uncached(
        connection,
        player.to_owned(),
        PATH,
        "org.mpris.MediaPlayer2",
    )
    .await
    .ok()?
    .get_property::<String>("Identity")
    .await
    .ok()
}

pub(super) fn players(
    connection: &Connection,
    following: &mut Following,
    changed: &Sender<Event>,
) -> Players {
    let names = block_on(async { DBusProxy::new(connection).await?.list_names().await })
        .unwrap_or_default();
    let buses: Vec<String> = names
        .iter()
        .map(|name| name.to_string())
        .filter(|name| name.starts_with(PREFIX))
        .collect();
    let read: Vec<Track> = block_on(join_all(buses.iter().map(|bus| read(connection, bus))))
        .into_iter()
        .flatten()
        .collect();
    following.select(read, changed)
}

pub(super) fn listen(connection: &Connection, events: Sender<Event>) {
    let rules = [
        MatchRule::builder()
            .msg_type(Type::Signal)
            .interface("org.freedesktop.DBus.Properties")
            .path(PATH)
            .build(),
        MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(PLAYER)
            .member("Seeked")
            .path(PATH)
            .build(),
        MatchRule::builder()
            .msg_type(Type::Signal)
            .interface("org.freedesktop.DBus")
            .member("NameOwnerChanged")
            .arg0ns("org.mpris.MediaPlayer2")
            .build(),
    ];
    for rule in rules.into_iter().flatten() {
        let events = events.clone();
        let _ = follow("island-media-signals", connection, rule, move |_| {
            events.send(Event::Changed).is_ok()
        });
    }
}
