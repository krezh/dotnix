use super::super::state::Activity;
use super::bus::{ACTIVE, CONNECTION, DEVICE, NM, NM_PATH, SETTINGS, get, owned, root, ssid};
use crate::dbus::uncached;
use std::collections::HashMap;
use zbus::OwnedVariant as OwnedValue;
use zbus::{Connection, OwnedObjectPath};

const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const ACTIVE_ACTIVATING: u32 = 1;
const ACTIVE_ACTIVATED: u32 = 2;

type Settings = HashMap<String, HashMap<String, OwnedValue>>;

/// A connection NetworkManager keeps.
#[derive(Clone, Debug)]
pub struct Saved {
    pub path: OwnedObjectPath,
    pub name: String,
    pub kind: String,
    pub ssid: Option<String>,
    pub endpoint: Option<String>,
}

impl Saved {
    pub fn is_vpn(&self) -> bool {
        matches!(self.kind.as_str(), "vpn" | "wireguard")
    }
}

fn text(settings: &Settings, group: &str, key: &str) -> Option<String> {
    owned(settings.get(group)?.get(key))
}

/// Each saved connection, without its secrets.
pub async fn saved(connection: &Connection) -> zbus::Result<Vec<Saved>> {
    let settings = uncached(connection, NM, SETTINGS_PATH, SETTINGS).await?;
    let paths: Vec<OwnedObjectPath> = settings.call("ListConnections", &()).await?;
    let mut all = Vec::new();
    for path in paths {
        let proxy = uncached(connection, NM, path.as_str().to_owned(), CONNECTION).await?;
        let Ok(found) = proxy.call::<_, _, Settings>("GetSettings", &()).await else {
            continue;
        };
        let kind = text(&found, "connection", "type").unwrap_or_default();
        let ssid = owned::<Vec<u8>>(
            found
                .get("802-11-wireless")
                .and_then(|group| group.get("ssid")),
        )
        .map(|bytes| ssid(&bytes));
        let endpoint = text(&found, "vpn", "remote").or_else(|| {
            found
                .get("vpn")
                .and_then(|group| owned::<HashMap<String, String>>(group.get("data")))
                .and_then(|data| {
                    ["remote", "gateway", "server"]
                        .into_iter()
                        .find_map(|key| data.get(key).cloned())
                })
        });
        all.push(Saved {
            path,
            name: text(&found, "connection", "id").unwrap_or_default(),
            kind,
            ssid,
            endpoint,
        });
    }
    Ok(all)
}

pub async fn activate(
    connection: &Connection,
    saved: &OwnedObjectPath,
    device: Option<&OwnedObjectPath>,
) -> zbus::Result<OwnedObjectPath> {
    let device = device.cloned().unwrap_or_else(|| root().into());
    uncached(connection, NM, NM_PATH, NM)
        .await?
        .call("ActivateConnection", &(saved, &device, root()))
        .await
}

pub async fn deactivate(connection: &Connection, active: &OwnedObjectPath) -> zbus::Result<()> {
    uncached(connection, NM, NM_PATH, NM)
        .await?
        .call("DeactivateConnection", &(active,))
        .await
}

pub async fn forget(connection: &Connection, saved: &OwnedObjectPath) -> zbus::Result<()> {
    uncached(connection, NM, saved.as_str().to_owned(), CONNECTION)
        .await?
        .call("Delete", &())
        .await
}

/// Where an active connection is: `None` once NetworkManager has let it go.
pub async fn activity(connection: &Connection, active: &OwnedObjectPath) -> Option<Activity> {
    let state: u32 = get(connection, active.as_str(), ACTIVE, "State")
        .await
        .ok()?;
    Some(activity_of(state))
}

pub(super) fn activity_of(state: u32) -> Activity {
    match state {
        ACTIVE_ACTIVATING => Activity::Connecting,
        ACTIVE_ACTIVATED => Activity::On,
        _ => Activity::Off,
    }
}

/// Why a device last changed state, as NetworkManager numbers its reasons.
pub async fn reason(connection: &Connection, device: &OwnedObjectPath) -> Option<u32> {
    let (_, reason): (u32, u32) = get(connection, device.as_str(), DEVICE, "StateReason")
        .await
        .ok()?;
    Some(reason)
}
