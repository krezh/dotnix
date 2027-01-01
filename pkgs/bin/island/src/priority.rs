//! Draws smoothly while the computer is busy, by asking rtkit to put the drawing ahead of other
//! programs.

use tracing::{info, warn};
use zbus::{Connection, block_on};

use crate::{dbus::uncached, supervisor};

const NAME: &str = "org.freedesktop.RealtimeKit1";
const PATH: &str = "/org/freedesktop/RealtimeKit1";
/// Ahead of ordinary programs at 0, and within the -15 rtkit allows.
const NICE: i32 = -10;

async fn raise(thread: u64) -> zbus::Result<()> {
    let connection = Connection::system().await?;
    uncached(&connection, NAME, PATH, NAME)
        .await?
        .call("MakeThreadHighPriority", &(thread, NICE))
        .await
}

/// Raises only the main thread, which draws. rtkit has the kernel start its later threads and
/// programs at the ordinary priority.
pub fn raise_drawing() {
    // The main thread has the process's own id.
    let thread = u64::from(std::process::id());
    supervisor::spawn("island-priority", move || match block_on(raise(thread)) {
        Ok(()) => info!(nice = NICE, "drawing ahead of other programs"),
        Err(error) => warn!("cannot draw ahead of other programs: {error}"),
    });
}
