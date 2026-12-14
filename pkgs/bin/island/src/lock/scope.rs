//! Moves the lock out of whatever started it, such as the bar or an idle daemon, whose service being
//! restarted would otherwise end the lock too and leave the screen locked with nothing to unlock it.

use tracing::debug;
use zbus::{Connection, Variant, block_on};

use crate::supervisor;

/// Puts `processes` in a unit of their own, without waiting for it.
pub fn leave(processes: Vec<u32>) {
    supervisor::spawn("island-lock-scope", move || {
        if let Err(error) = moved(&processes) {
            debug!("the lock stays in the unit it was started in: {error}");
        }
    });
}

fn moved(processes: &[u32]) -> zbus::Result<()> {
    let unit = format!("island-lock-{}.scope", std::process::id());
    let properties: Vec<(&str, Variant)> = vec![
        ("Description", Variant::from("island's lock screen")),
        ("PIDs", Variant::from(processes.to_vec())),
        ("CollectMode", Variant::from("inactive-or-failed")),
    ];
    let auxiliary: Vec<(&str, Vec<(&str, Variant)>)> = Vec::new();
    block_on(async {
        Connection::session()
            .await?
            .call_method(
                Some("org.freedesktop.systemd1"),
                "/org/freedesktop/systemd1",
                Some("org.freedesktop.systemd1.Manager"),
                "StartTransientUnit",
                &(unit.as_str(), "fail", properties, auxiliary),
            )
            .await
    })?;
    Ok(())
}
