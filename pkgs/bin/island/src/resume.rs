//! Hears the machine go to sleep and wake, which timers that sleep through it do not notice, and
//! holds it back from sleeping.

use std::os::fd::OwnedFd;

use futures::{Stream, StreamExt, future::ready};
use tracing::{debug, warn};
use zbus::{Connection, MatchRule, MessageStream, block_on, message::Type};

use crate::{dbus::uncached, logind, supervisor};

/// Holds the machine back from sleeping, for `why`, until the returned descriptor is dropped or
/// for as long as logind allows.
pub async fn hold_sleep(connection: &Connection, why: &str) -> zbus::Result<OwnedFd> {
    let held: zbus::OwnedFd = uncached(
        connection,
        logind::NAME,
        logind::MANAGER_PATH,
        logind::MANAGER,
    )
    .await?
    .call("Inhibit", &("sleep", "island", why, "delay"))
    .await?;
    Ok(held.into())
}

pub async fn falling_asleep(connection: &Connection) -> zbus::Result<bool> {
    uncached(
        connection,
        logind::NAME,
        logind::MANAGER_PATH,
        logind::MANAGER,
    )
    .await?
    .get_property("PreparingForSleep")
    .await
}

/// Says `true` as the machine is about to sleep and `false` once it has woken.
pub async fn sleeps(connection: &Connection) -> zbus::Result<impl Stream<Item = bool>> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(logind::NAME)
        .interface(logind::MANAGER)
        .member("PrepareForSleep")
        .path(logind::MANAGER_PATH)
        .build()?;
    let stream = MessageStream::for_match_rule(rule, connection, None).await?;
    Ok(stream.filter_map(|message| {
        ready(
            message
                .ok()
                .and_then(|message| message.body().deserialize().ok()),
        )
    }))
}

async fn follow(resumed: &mut impl FnMut()) -> zbus::Result<()> {
    let connection = Connection::system().await?;
    let mut sleeps = sleeps(&connection).await?;
    while let Some(sleeping) = sleeps.next().await {
        if !sleeping {
            debug!("the machine woke");
            resumed();
        }
    }
    Ok(())
}

pub fn listen(mut resumed: impl FnMut() + Send + 'static) {
    supervisor::spawn("island-resume", move || {
        if let Err(error) = block_on(follow(&mut resumed)) {
            warn!("cannot hear the machine wake: {error}");
        }
    });
}
