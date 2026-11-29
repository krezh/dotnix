//! Whether the session is locked, as logind's `LockedHint` tells it, and hearing it unlock.

use std::collections::HashMap;

use futures::StreamExt;
use tracing::{debug, warn};
use zbus::{Connection, MatchRule, Message, MessageStream, OwnedVariant, block_on, message::Type};

use crate::{dbus::uncached, logind, supervisor};

pub async fn locked(connection: &Connection) -> Option<bool> {
    uncached(
        connection,
        logind::NAME,
        logind::SESSION_PATH,
        logind::SESSION,
    )
    .await
    .ok()?
    .get_property::<bool>("LockedHint")
    .await
    .ok()
}

/// Changes to logind's sessions' properties; [`about_lock`] tells those that may be the lock.
pub async fn changes(connection: &Connection) -> zbus::Result<MessageStream> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(logind::NAME)
        .interface("org.freedesktop.DBus.Properties")
        .member("PropertiesChanged")
        .arg(0, logind::SESSION)
        .build()?;
    MessageStream::for_match_rule(rule, connection, None).await
}

/// Whether a change names `LockedHint`, as changed or no longer known.
pub fn about_lock(message: &zbus::Result<Message>) -> bool {
    let Ok(message) = message else {
        return false;
    };
    message
        .body()
        .deserialize::<(String, HashMap<String, OwnedVariant>, Vec<String>)>()
        .is_ok_and(|(_, changed, invalidated)| {
            changed.contains_key(LOCKED) || invalidated.iter().any(|name| name == LOCKED)
        })
}

const LOCKED: &str = "LockedHint";

async fn follow(unlocked: &mut impl FnMut()) -> zbus::Result<()> {
    let connection = Connection::system().await?;
    let mut stream = changes(&connection).await?;
    let mut last = locked(&connection).await.unwrap_or(false);
    while let Some(message) = stream.next().await {
        if !about_lock(&message) {
            continue;
        }
        let current = locked(&connection).await.unwrap_or(last);
        if last && !current {
            debug!("the session unlocked");
            unlocked();
        }
        last = current;
    }
    Ok(())
}

pub fn listen_unlocked(mut unlocked: impl FnMut() + Send + 'static) {
    supervisor::spawn("island-unlock", move || {
        if let Err(error) = block_on(follow(&mut unlocked)) {
            warn!("cannot hear the session unlock: {error}");
        }
    });
}
