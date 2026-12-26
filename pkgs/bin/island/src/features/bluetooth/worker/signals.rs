use super::super::agent::{self, Asked};
use super::super::bluez;
use super::world::World;
use crate::profile;
use crate::sync::lock;
use std::collections::HashMap;
use std::sync::Mutex;
use tracing::debug;
use zbus::{Connection, MatchRule, Message, MessageStream, OwnedObjectPath, OwnedVariant};

impl World {
    pub(super) async fn reload(&mut self, connection: &Connection) {
        match bluez::objects(connection).await {
            Ok(objects) => self.objects = objects,
            Err(error) => {
                debug!("cannot read BlueZ: {error}");
                self.objects.clear();
            }
        }
    }

    /// Folds one of BlueZ's signals into what is known.
    fn apply(&mut self, message: &Message) -> bool {
        let header = message.header();
        let Some(member) = header.member() else {
            return false;
        };
        let body = message.body();
        match member.as_str() {
            "InterfacesAdded" => {
                let Ok((path, interfaces)) = body.deserialize::<(
                    OwnedObjectPath,
                    HashMap<String, HashMap<String, OwnedVariant>>,
                )>() else {
                    return false;
                };
                self.objects.entry(path).or_default().extend(interfaces);
                true
            }
            "InterfacesRemoved" => {
                let Ok((path, gone)) = body.deserialize::<(OwnedObjectPath, Vec<String>)>() else {
                    return false;
                };
                if let Some(interfaces) = self.objects.get_mut(&path) {
                    for interface in gone {
                        interfaces.remove(&interface);
                    }
                    if interfaces.is_empty() {
                        self.objects.remove(&path);
                    }
                }
                true
            }
            "PropertiesChanged" => {
                let Some(path) = header
                    .path()
                    .map(|path| OwnedObjectPath::from(path.to_owned()))
                else {
                    return false;
                };
                let Ok((interface, changed, invalidated)) =
                    body.deserialize::<(String, HashMap<String, OwnedVariant>, Vec<String>)>()
                else {
                    return false;
                };
                let props = self
                    .objects
                    .entry(path)
                    .or_default()
                    .entry(interface)
                    .or_default();
                props.extend(changed);
                for name in invalidated {
                    props.remove(&name);
                }
                true
            }
            _ => false,
        }
    }

    pub(super) async fn changed(
        &mut self,
        connection: &Connection,
        asked: &Mutex<Asked>,
        message: Message,
    ) -> bool {
        let restarted = message
            .header()
            .member()
            .is_some_and(|member| member.as_str() == "NameOwnerChanged");
        let gone = restarted
            && message
                .body()
                .deserialize::<(String, String, String)>()
                .is_ok_and(|(_, _, owner)| owner.is_empty());
        if gone {
            self.objects.clear();
            lock(asked).clear();
            true
        } else if restarted {
            // BlueZ came back: read it afresh and be its agent again.
            self.reload(connection).await;
            if !self.objects.is_empty() && !profile::preview() {
                let _ = bluez::register_agent(connection, agent::PATH).await;
            }
            true
        } else {
            self.apply(&message)
        }
    }
}

async fn listen(connection: &Connection, rule: &str) -> zbus::Result<MessageStream> {
    MessageStream::for_match_rule(MatchRule::try_from(rule)?, connection, None).await
}

pub(super) async fn listen_all(
    listening: &Connection,
) -> zbus::Result<(MessageStream, MessageStream)> {
    let signals = listen(listening, "type='signal',sender='org.bluez'").await?;
    let owner_rule = "type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.bluez'";
    let owner = listen(listening, owner_rule).await?;
    Ok((signals, owner))
}
