use crate::dbus::uncached;
use std::collections::HashMap;
use zbus::{Connection, ObjectPath, OwnedVariant as OwnedValue};
pub(super) const NM: &str = "org.freedesktop.NetworkManager";
pub(super) const NM_PATH: &str = "/org/freedesktop/NetworkManager";
pub(super) const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
pub(super) const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
pub(super) const CONNECTION: &str = "org.freedesktop.NetworkManager.Settings.Connection";
pub(super) const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
pub(super) const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
pub(super) const ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
pub(super) const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";

pub(super) fn root() -> ObjectPath<'static> {
    ObjectPath::from_static_str_unchecked("/")
}

pub(super) fn owned<T>(value: Option<&OwnedValue>) -> Option<T>
where
    T: TryFrom<OwnedValue>,
{
    value?.try_clone().ok()?.try_into().ok()
}

pub(super) fn ssid(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub(super) async fn get<T>(
    connection: &Connection,
    path: &str,
    interface: &'static str,
    name: &str,
) -> zbus::Result<T>
where
    T: serde::de::DeserializeOwned + zbus::Type,
{
    uncached(connection, NM, path.to_owned(), interface)
        .await?
        .get_property(name)
        .await
}

pub type Properties = HashMap<String, OwnedValue>;
