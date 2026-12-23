//! What logind says: what holds the session back from going idle, asking for it to be locked, and
//! the machine waking; and asking it to suspend.

use std::{collections::HashMap, sync::mpsc::Sender};

use futures::StreamExt;
use tracing::{info, warn};
use zbus::{Connection, MatchRule, Message, MessageStream, OwnedVariant, block_on, message::Type};

use super::{
    plan::Heard,
    state::{Awake, By},
};
use crate::{
    dbus::{follow, uncached},
    logind, resume,
    supervisor::{self, Ended},
};

type Inhibitor = (String, String, String, String, u32, u32);

/// Whatever blocks logind from going idle, as `systemd-inhibit --what=idle` does.
async fn blocking(connection: &Connection) -> zbus::Result<Vec<Awake>> {
    let listed: Vec<Inhibitor> = uncached(
        connection,
        logind::NAME,
        logind::MANAGER_PATH,
        logind::MANAGER,
    )
    .await?
    .call("ListInhibitors", &())
    .await?;
    Ok(listed
        .into_iter()
        .filter(|(what, _, _, mode, _, _)| {
            mode == "block" && what.split(':').any(|what| what == "idle")
        })
        .map(|(_, who, why, ..)| Awake {
            who,
            why,
            by: By::System,
        })
        .collect())
}

const BLOCKED: &str = "BlockInhibited";

fn about_blocks(message: &zbus::Result<Message>) -> bool {
    let Ok(message) = message else {
        return false;
    };
    message
        .body()
        .deserialize::<(String, HashMap<String, OwnedVariant>, Vec<String>)>()
        .is_ok_and(|(_, changed, invalidated)| {
            changed.contains_key(BLOCKED) || invalidated.iter().any(|name| name == BLOCKED)
        })
}

async fn follow_blocks(heard: &Sender<Heard>) -> zbus::Result<Ended> {
    let connection = Connection::system().await?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(logind::NAME)
        .interface("org.freedesktop.DBus.Properties")
        .member("PropertiesChanged")
        .path(logind::MANAGER_PATH)
        .arg(0, logind::MANAGER)
        .build()?;
    let mut stream = MessageStream::for_match_rule(rule, &connection, None).await?;
    let mut last = blocking(&connection).await?;
    if heard.send(Heard::System(last.clone())).is_err() {
        return Ok(Ended::Unwanted);
    }
    while let Some(message) = stream.next().await {
        if !about_blocks(&message) {
            continue;
        }
        let now = blocking(&connection).await?;
        if now != last {
            last = now.clone();
            if heard.send(Heard::System(now)).is_err() {
                return Ok(Ended::Unwanted);
            }
        }
    }
    Ok(Ended::Lost)
}

fn follow_lock(heard: Sender<Heard>) -> zbus::Result<()> {
    let connection = block_on(Connection::system())?;
    let path = block_on(logind::session_path(&connection))?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(logind::NAME)
        .interface(logind::SESSION)
        .member("Lock")
        .path(path)
        .build()?;
    follow("island-idle-lock", &connection, rule, move |_| {
        info!("logind asks to lock the session");
        heard.send(Heard::LockAsked).is_ok()
    })
}

pub fn listen(heard: &Sender<Heard>) {
    let blocks = heard.clone();
    let followed = supervisor::supervise("idle-blocks", move || {
        block_on(follow_blocks(&blocks)).unwrap_or_else(|error| {
            Ended::Failed(format!(
                "cannot hear what keeps logind from idling: {error}"
            ))
        })
    });
    if let Err(error) = followed {
        warn!("cannot hear what keeps logind from idling: {error}");
    }
    let locks = heard.clone();
    supervisor::spawn("island-idle-lock-listen", move || {
        if let Err(error) = follow_lock(locks) {
            warn!("cannot hear logind ask to lock the session: {error}");
        }
    });
    let woke = heard.clone();
    resume::listen(move || {
        let _ = woke.send(Heard::Woke);
    });
}

pub fn suspend(heard: Sender<Heard>) {
    supervisor::spawn("island-idle-suspend", move || {
        let asked = block_on(async {
            let connection = Connection::system().await?;
            uncached(
                &connection,
                logind::NAME,
                logind::MANAGER_PATH,
                logind::MANAGER,
            )
            .await?
            .call::<_, _, ()>("Suspend", &(false,))
            .await
        });
        match asked {
            Ok(()) => info!("suspending, as nothing was touched"),
            Err(error) => {
                warn!("cannot suspend: {error}");
                let _ = heard.send(Heard::SuspendRefused);
            }
        }
    });
}
