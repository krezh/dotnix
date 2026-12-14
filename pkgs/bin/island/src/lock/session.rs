//! Telling logind the session is locked, and hearing it ask for it to be unlocked, as
//! `loginctl unlock-session` does.

use std::sync::mpsc;

use futures::channel::mpsc::UnboundedSender;
use tracing::{info, warn};
use zbus::{Connection, MatchRule, OwnedObjectPath, block_on, message::Type};

use super::news::News;
use crate::{
    dbus::{follow, uncached},
    logind, supervisor,
};

/// Says whether the session is locked, one at a time and in the order asked, so that an unlock
/// right after a lock is never overtaken by it.
#[derive(Clone)]
pub struct Hints(mpsc::Sender<(bool, mpsc::Sender<()>)>);

impl Hints {
    pub fn start() -> Self {
        let (asks, asked) = mpsc::channel::<(bool, mpsc::Sender<()>)>();
        supervisor::spawn("island-lock-hint", move || {
            for (locked, said) in asked {
                hint(locked);
                let _ = said.send(());
            }
        });
        Self(asks)
    }

    /// Says `locked` after whatever was asked before; what it returns hears once it has been said.
    pub fn say(&self, locked: bool) -> mpsc::Receiver<()> {
        let (said, saying) = mpsc::channel();
        let _ = self.0.send((locked, said));
        saying
    }
}

/// Says whether the session is locked.
pub fn hint(locked: bool) {
    let told = block_on(async {
        let connection = Connection::system().await?;
        let session = uncached(
            &connection,
            logind::NAME,
            logind::SESSION_PATH,
            logind::SESSION,
        )
        .await?;
        session.call::<_, _, ()>("SetLockedHint", &(locked,)).await
    });
    if let Err(error) = told {
        warn!(locked, "cannot tell logind about the lock: {error}");
    }
}

/// Signals come from the session's own path, not the one that stands for whoever asks.
async fn path(connection: &Connection) -> zbus::Result<OwnedObjectPath> {
    uncached(
        connection,
        logind::NAME,
        logind::MANAGER_PATH,
        logind::MANAGER,
    )
    .await?
    .call("GetSession", &("auto",))
    .await
}

fn hear(news: UnboundedSender<News>) -> zbus::Result<()> {
    let connection = block_on(Connection::system())?;
    let path = block_on(path(&connection))?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(logind::NAME)
        .interface(logind::SESSION)
        .member("Unlock")
        .path(path)
        .build()?;
    follow("island-unlock", &connection, rule, move |_| {
        info!("logind asks to unlock the session");
        news.unbounded_send(News::Unlock).is_ok()
    })
}

pub fn listen(news: UnboundedSender<News>) {
    supervisor::spawn("island-unlock-listen", move || {
        if let Err(error) = hear(news) {
            warn!("cannot hear logind unlock the session: {error}");
        }
    });
}
