//! Answers apps asking for the screen to stay awake, as `org.freedesktop.ScreenSaver`. What they
//! asked is kept in a file, so a restarted island still knows of it.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError, mpsc::Sender},
};

use tracing::{debug, info, warn};
use zbus::{
    Connection, MatchRule, block_on, connection,
    fdo::{DBusProxy, RequestNameFlags, RequestNameReply},
    interface,
    message::{Header, Type},
    names::BusName,
};

use super::{
    inhibits::Inhibits,
    plan::Heard,
    state::{Awake, By},
};
use crate::{dbus, paths, profile};

const NAME: &str = "org.freedesktop.ScreenSaver";
/// Apps ask at either.
const PATHS: [&str; 2] = ["/org/freedesktop/ScreenSaver", "/ScreenSaver"];

#[derive(Clone)]
struct Shared {
    inhibits: Arc<Mutex<Inhibits>>,
    file: Option<PathBuf>,
    heard: Arc<Mutex<Sender<Heard>>>,
}

impl Shared {
    /// Applies `change`, and where it changed anything, keeps it and says so.
    fn change(&self, change: impl FnOnce(&mut Inhibits) -> bool) {
        let mut inhibits = self.inhibits.lock().unwrap_or_else(PoisonError::into_inner);
        if !change(&mut inhibits) {
            return;
        }
        if let Some(file) = &self.file
            && let Err(error) = inhibits.save(file)
        {
            warn!("cannot keep what keeps the screen awake: {error}");
        }
        let apps = awake(&inhibits);
        let heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = heard.send(Heard::Apps(apps));
    }
}

fn awake(inhibits: &Inhibits) -> Vec<Awake> {
    inhibits
        .held()
        .iter()
        .map(|held| Awake {
            who: held.app.clone(),
            why: held.reason.clone(),
            by: By::App,
        })
        .collect()
}

struct ScreenSaver(Shared);

#[interface(name = "org.freedesktop.ScreenSaver")]
impl ScreenSaver {
    fn inhibit(
        &self,
        application_name: String,
        reason_for_inhibit: String,
        #[zbus(header)] header: Header<'_>,
    ) -> u32 {
        let owner = header.sender().map(ToString::to_string).unwrap_or_default();
        let mut cookie = 0;
        self.0.change(|inhibits| {
            cookie = inhibits.add(&owner, &application_name, &reason_for_inhibit);
            true
        });
        debug!(
            app = application_name,
            reason = reason_for_inhibit,
            cookie,
            "an app keeps the screen awake"
        );
        cookie
    }

    fn un_inhibit(&self, cookie: u32) {
        debug!(cookie, "an app lets the screen go idle");
        self.0.change(|inhibits| inhibits.remove(cookie));
    }
}

/// Keeps the connection for as long as it answers.
pub struct Served {
    connection: Connection,
    /// Why apps asking are not heard yet, such as another program answering them.
    pub unheard: Option<String>,
}

impl Served {
    /// Takes the name apps ask at.
    pub fn answer(&mut self) {
        let reply = block_on(
            self.connection
                .request_name_with_flags(NAME, RequestNameFlags::REPLACE_EXISTING),
        );
        self.unheard = match reply {
            Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => {
                info!(
                    name = NAME,
                    "answering apps that ask the screen to stay awake"
                );
                None
            }
            Ok(_) => Some(format!(
                "another program answers {NAME}, so island takes over once that one stops"
            )),
            Err(error) => Some(format!("cannot request {NAME}: {error}")),
        };
        if let Some(unheard) = &self.unheard {
            warn!("{unheard}");
        }
    }

    /// Leaves the name to whichever program wants it.
    pub fn stop_answering(&mut self) {
        self.unheard = None;
        if let Err(error) = block_on(self.connection.release_name(NAME)) {
            warn!("cannot release {NAME}: {error}");
        }
    }
}

fn file() -> Option<PathBuf> {
    let name = format!("{}-idle-inhibits.json", profile::folder());
    paths::runtime_root().map(|root| root.join(name))
}

/// What a restarted island finds asked before, less what apps since gone asked.
async fn restore(connection: &Connection, file: Option<&PathBuf>) -> Inhibits {
    let Some(file) = file else {
        return Inhibits::default();
    };
    let mut inhibits = Inhibits::load(file);
    let mut there = Vec::new();
    if let Ok(bus) = DBusProxy::new(connection).await {
        for held in inhibits.held() {
            let name = BusName::try_from(held.owner.as_str());
            if let Ok(name) = name
                && bus.name_has_owner(name).await.unwrap_or(false)
            {
                there.push(held.owner.clone());
            }
        }
    }
    inhibits.keep(|owner| there.iter().any(|there| there == owner));
    inhibits
}

fn follow_name(connection: &Connection, heard: Sender<Heard>) -> zbus::Result<()> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameAcquired")
        .arg(0, NAME)
        .build()?;
    dbus::follow("island-idle-name", connection, rule, move |_| {
        heard.send(Heard::Answering).is_ok()
    })
}

/// Lets go of all an app asked for as it leaves the bus.
fn follow_leaving(connection: &Connection, shared: Shared) -> zbus::Result<()> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .build()?;
    dbus::follow("island-idle-leaving", connection, rule, move |message| {
        if let Ok((name, _, new)) = message.body().deserialize::<(String, String, String)>()
            && new.is_empty()
            && name.starts_with(':')
        {
            shared.change(|inhibits| inhibits.forget(&name));
        }
        true
    })
}

pub fn serve(heard: Sender<Heard>) -> Result<Served, String> {
    let file = file();
    let answering = heard.clone();
    let shared = Shared {
        inhibits: Arc::default(),
        file: file.clone(),
        heard: Arc::new(Mutex::new(heard)),
    };
    let connection = block_on(
        connection::Builder::session()
            .serve_at(PATHS[0], ScreenSaver(shared.clone()))
            .serve_at(PATHS[1], ScreenSaver(shared.clone()))
            .build(),
    )
    .map_err(|error| format!("cannot connect to the session bus: {error}"))?;
    let restored = block_on(restore(&connection, file.as_ref()));
    if !restored.held().is_empty() {
        info!(
            apps = restored.held().len(),
            "still keeping the screen awake for apps that asked before island restarted"
        );
    }
    shared.change(|inhibits| {
        *inhibits = restored;
        true
    });
    if let Err(error) = follow_leaving(&connection, shared) {
        warn!("cannot hear apps leave, so what they asked may outlast them: {error}");
    }
    if let Err(error) = follow_name(&connection, answering) {
        warn!("cannot hear when {NAME} comes free: {error}");
    }
    let mut served = Served {
        connection,
        unheard: None,
    };
    served.answer();
    Ok(served)
}
