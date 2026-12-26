use super::super::state::Security;
use super::bus::{NM, NM_PATH, WIRELESS};
use crate::dbus::uncached;
use std::collections::HashMap;
use zbus::Variant as Value;
use zbus::{Connection, OwnedObjectPath};

const SEC_KEY_MGMT_802_1X: u32 = 0x200;
const SEC_KEY_MGMT_SAE: u32 = 0x400;
const PRIVACY: u32 = 0x1;

pub(super) fn security(flags: u32, wpa: u32, rsn: u32) -> Security {
    if (wpa | rsn) & SEC_KEY_MGMT_802_1X != 0 {
        Security::Enterprise
    } else if rsn & SEC_KEY_MGMT_SAE != 0 {
        Security::Wpa3
    } else if wpa | rsn != 0 || flags & PRIVACY != 0 {
        Security::Wpa2
    } else {
        Security::Open
    }
}

pub async fn set_wireless(connection: &Connection, enabled: bool) -> zbus::Result<()> {
    uncached(connection, NM, NM_PATH, NM)
        .await?
        .set_property("WirelessEnabled", enabled)
        .await
        .map_err(Into::into)
}

pub async fn scan(connection: &Connection, device: &OwnedObjectPath) -> zbus::Result<()> {
    let options: HashMap<&str, Value<'_>> = HashMap::new();
    uncached(connection, NM, device.as_str().to_owned(), WIRELESS)
        .await?
        .call("RequestScan", &(options,))
        .await
}

/// Saves a connection for the network `ap` and brings it up; the saved connection and the active
/// one, so a failure can take the saved one back.
pub async fn join(
    connection: &Connection,
    device: &OwnedObjectPath,
    ap: &OwnedObjectPath,
    security: Security,
    password: &str,
) -> zbus::Result<(OwnedObjectPath, OwnedObjectPath)> {
    let mut settings: HashMap<&str, HashMap<&str, Value<'_>>> = HashMap::new();
    let key_mgmt = match security {
        Security::Wpa2 => Some("wpa-psk"),
        Security::Wpa3 => Some("sae"),
        Security::Open | Security::Enterprise => None,
    };
    if let Some(key_mgmt) = key_mgmt {
        settings.insert(
            "802-11-wireless-security",
            HashMap::from([
                ("key-mgmt", Value::from(key_mgmt)),
                ("psk", Value::from(password)),
            ]),
        );
    }
    uncached(connection, NM, NM_PATH, NM)
        .await?
        .call("AddAndActivateConnection", &(settings, device, ap))
        .await
}

/// NetworkManager's reasons a Wi-Fi connection ends without coming up that point at the password.
const SECRET_REASONS: [u32; 5] = [7, 8, 9, 10, 11];

pub fn password_failure(reason: u32) -> bool {
    SECRET_REASONS.contains(&reason)
}

#[cfg(test)]
#[path = "wifi_test.rs"]
mod tests;
