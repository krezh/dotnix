use super::bus::{ACCESS_POINT, CONNECTION, PROPERTIES, Properties, SETTINGS, owned};
use futures::{Stream, StreamExt, future, stream};
use zbus::{Connection, MatchRule, Message, MessageStream, OwnedObjectPath, block_on};

/// What an access point's change said, when it is only how strong it is or when it was last
/// seen, which island follows without reading everything again.
#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Strength(u8),
    Nothing,
}

/// From a `PropertiesChanged` signal's interface, changed and invalidated properties.
fn seen(interface: &str, changed: &Properties, invalidated: &[String]) -> Option<Seen> {
    let quiet = interface == ACCESS_POINT
        && invalidated.is_empty()
        && changed
            .keys()
            .all(|name| matches!(name.as_str(), "Strength" | "LastSeen"));
    if !quiet {
        return None;
    }
    Some(owned(changed.get("Strength")).map_or(Seen::Nothing, Seen::Strength))
}

pub enum Change {
    /// NetworkManager said something changed, or came or went; `true` when the saved connections
    /// did.
    Bus(bool),
    /// Only how strong an access point is changed.
    Strength(OwnedObjectPath, u8),
}

fn saved_changed(interface: Option<&str>, member: Option<&str>) -> bool {
    matches!(
        (interface, member),
        (Some(SETTINGS), Some("NewConnection" | "ConnectionRemoved"))
            | (Some(CONNECTION), Some("Updated"))
    )
}

/// What a signal from NetworkManager means for the worker; `None` for one that changes nothing
/// island shows.
fn event_of(message: &Message) -> Option<Change> {
    let header = message.header();
    let interface = header.interface().map(|name| name.as_str());
    let member = header.member().map(|name| name.as_str());
    if (interface, member) == (Some(PROPERTIES), Some("PropertiesChanged"))
        && let Some(path) = header.path()
        && let Ok((on, changed, invalidated)) = message
            .body()
            .deserialize::<(String, Properties, Vec<String>)>()
        && let Some(seen) = seen(&on, &changed, &invalidated)
    {
        return match seen {
            Seen::Strength(strength) => Some(Change::Strength(path.to_owned().into(), strength)),
            Seen::Nothing => None,
        };
    }
    Some(Change::Bus(saved_changed(interface, member)))
}

fn listen(connection: &Connection, rule: &str) -> zbus::Result<MessageStream> {
    block_on(async {
        MessageStream::for_match_rule(MatchRule::try_from(rule)?, connection, None).await
    })
}

pub fn changes(listening: &Connection) -> zbus::Result<impl Stream<Item = Change>> {
    let signals = listen(
        listening,
        "type='signal',sender='org.freedesktop.NetworkManager'",
    )?;
    let owner = listen(
        listening,
        "type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.freedesktop.NetworkManager'",
    )?;
    let signals = signals.filter_map(|message| {
        future::ready(match message {
            Ok(message) => event_of(&message),
            Err(_) => Some(Change::Bus(false)),
        })
    });
    Ok(stream::select(signals, owner.map(|_| Change::Bus(true))))
}

#[cfg(test)]
#[path = "signals_test.rs"]
mod tests;
