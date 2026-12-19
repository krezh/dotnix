//! A locked keyring is asked to unlock, which may show its prompt.

#![forbid(unsafe_code)]

use std::{collections::HashMap, time::Duration};

use futures::StreamExt;
use rustix::rand::{GetRandomFlags, getrandom};
use tracing::info;
use zbus::{
    Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Proxy, Variant, block_on,
    message::Type,
};
use zeroize::Zeroize;

use crate::{dbus::uncached, lock::SecretBytes};

const SECRETS: &str = "org.freedesktop.secrets";
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const SERVICE: &str = "org.freedesktop.Secret.Service";
const COLLECTION: &str = "org.freedesktop.Secret.Collection";
const ITEM: &str = "org.freedesktop.Secret.Item";
const PROMPT: &str = "org.freedesktop.Secret.Prompt";
const PROMPT_TIMEOUT: Duration = Duration::from_secs(120);

/// Session, parameters, value and content type.
type Secret = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

fn attributes() -> HashMap<&'static str, &'static str> {
    HashMap::from([("application", "island"), ("purpose", "database-key")])
}

/// The Secret Service's "nothing" path.
fn none(path: &OwnedObjectPath) -> bool {
    path.as_str() == "/"
}

fn random_key() -> Result<SecretBytes, String> {
    let mut key = SecretBytes::new(32)?;
    let bytes = key.as_mut_bytes();
    let mut offset = 0;
    while offset < bytes.len() {
        let filled = rustix::io::retry_on_intr(|| {
            getrandom(&mut bytes[offset..], GetRandomFlags::empty())
        })
        .map_err(|error| format!("cannot make a key: {error}"))?;
        if filled == 0 {
            return Err("cannot make a key: unexpected empty getrandom".to_owned());
        }
        offset += filled;
    }
    Ok(key)
}

/// Why there is no key.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The keyring stayed locked: its prompt was dismissed or left unanswered, or it would have
    /// had to ask and was told not to.
    Refused(String),
    Other(String),
}

impl From<String> for Failure {
    fn from(error: String) -> Self {
        Self::Other(error)
    }
}

/// False when the user dismissed it. With `ask` off, a prompt is dismissed unseen and counts as
/// refused.
fn run_prompt(
    connection: &Connection,
    prompt: &OwnedObjectPath,
    ask: bool,
) -> Result<bool, Failure> {
    if none(prompt) {
        return Ok(true);
    }
    if !ask {
        let _ = block_on(async {
            uncached(connection, SECRETS, prompt.as_str(), PROMPT)
                .await?
                .call::<_, _, ()>("Dismiss", &())
                .await
        });
        return Ok(false);
    }
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(PROMPT)
        .member("Completed")
        .path(prompt.as_str())
        .build()
        .map_err(|error| error.to_string())?;
    let mut completed = block_on(MessageStream::for_match_rule(rule, connection, None))
        .map_err(|error| error.to_string())?;
    block_on(async {
        uncached(connection, SECRETS, prompt.as_str(), PROMPT)
            .await?
            .call::<_, _, ()>("Prompt", &("",))
            .await
    })
    .map_err(|error| format!("cannot show the keyring prompt: {error}"))?;
    let (sender, done) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        block_on(async {
            while let Some(message) = completed.next().await {
                let Ok(message) = message else {
                    continue;
                };
                let dismissed = message
                    .body()
                    .deserialize::<(bool, OwnedVariant)>()
                    .map_or(true, |(dismissed, _)| dismissed);
                let _ = sender.send(dismissed);
                break;
            }
        });
    });
    match done.recv_timeout(PROMPT_TIMEOUT) {
        Ok(dismissed) => Ok(!dismissed),
        Err(_) => Err(Failure::Refused(
            "the keyring prompt was not answered".to_owned(),
        )),
    }
}

fn unlock(
    connection: &Connection,
    service: &Proxy<'_>,
    paths: Vec<OwnedObjectPath>,
    ask: bool,
) -> Result<(), Failure> {
    let (_, prompt): (Vec<OwnedObjectPath>, OwnedObjectPath) =
        block_on(service.call("Unlock", &(paths,)))
            .map_err(|error| format!("cannot unlock the keyring: {error}"))?;
    if run_prompt(connection, &prompt, ask)? {
        Ok(())
    } else {
        Err(Failure::Refused("the keyring stayed locked".to_owned()))
    }
}

/// Made and stored the first time. With `ask` off, a locked keyring is not asked to unlock.
pub fn database_key(ask: bool) -> Result<SecretBytes, Failure> {
    let connection =
        block_on(Connection::session()).map_err(|error| format!("no session bus: {error}"))?;
    let (service, session): (Proxy<'_>, OwnedObjectPath) = block_on(async {
        let service = uncached(&connection, SECRETS, SERVICE_PATH, SERVICE).await?;
        let (_, session): (OwnedVariant, OwnedObjectPath) = service
            .call("OpenSession", &("plain", Variant::from("")))
            .await?;
        Ok::<_, zbus::Error>((service, session))
    })
    .map_err(|error| format!("no keyring (Secret Service): {error}"))?;

    let (unlocked, locked): (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) =
        block_on(service.call("SearchItems", &(attributes(),)))
            .map_err(|error| format!("cannot search the keyring: {error}"))?;
    let item = match (unlocked.into_iter().next(), locked.into_iter().next()) {
        (Some(item), _) => Some(item),
        (None, Some(item)) => {
            unlock(&connection, &service, vec![item.clone()], ask)?;
            Some(item)
        }
        (None, None) => None,
    };
    if let Some(item) = item {
        let (_, _, mut key, _): Secret = block_on(async {
            uncached(&connection, SECRETS, item.as_str(), ITEM)
                .await?
                .call("GetSecret", &(&session,))
                .await
        })
        .map_err(|error| format!("cannot read the database key: {error}"))?;
        let locked_key = SecretBytes::from_slice(&key);
        key.as_mut_slice().zeroize();
        return Ok(locked_key?);
    }

    let collection: OwnedObjectPath = block_on(service.call("ReadAlias", &("default",)))
        .map_err(|error| format!("cannot find the keyring: {error}"))?;
    if none(&collection) {
        return Err(Failure::Other(
            "the keyring has no default collection".to_owned(),
        ));
    }
    unlock(&connection, &service, vec![collection.clone()], ask)?;
    let key = random_key()?;
    let properties: HashMap<&str, Variant> = HashMap::from([
        (
            "org.freedesktop.Secret.Item.Label",
            Variant::from("island database key"),
        ),
        (
            "org.freedesktop.Secret.Item.Attributes",
            Variant::from(attributes()),
        ),
    ]);
    let secret = (
        &session,
        &[] as &[u8],
        key.as_bytes(),
        "application/octet-stream",
    );
    let (_, prompt): (OwnedObjectPath, OwnedObjectPath) = block_on(async {
        uncached(&connection, SECRETS, collection.as_str(), COLLECTION)
            .await?
            .call("CreateItem", &(properties, secret, true))
            .await
    })
    .map_err(|error| format!("cannot store the database key: {error}"))?;
    if !run_prompt(&connection, &prompt, ask)? {
        return Err(Failure::Refused(
            "storing the database key was refused".to_owned(),
        ));
    }
    info!("made a new database key and stored it in the keyring");
    Ok(key)
}
