//! logind's D-Bus names, and the session's own path.

use zbus::{Connection, OwnedObjectPath};

use crate::dbus::uncached;

pub const NAME: &str = "org.freedesktop.login1";
pub const SESSION_PATH: &str = "/org/freedesktop/login1/session/auto";
pub const SESSION: &str = "org.freedesktop.login1.Session";
pub const MANAGER_PATH: &str = "/org/freedesktop/login1";
pub const MANAGER: &str = "org.freedesktop.login1.Manager";

/// Signals come from the session's own path, not the one that stands for whoever asks.
pub async fn session_path(connection: &Connection) -> zbus::Result<OwnedObjectPath> {
    uncached(connection, NAME, MANAGER_PATH, MANAGER)
        .await?
        .call("GetSession", &("auto",))
        .await
}
