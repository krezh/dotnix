use super::super::agent::Asked;
use super::super::bluez;
use crate::sync::lock;
use std::sync::Mutex;
use zbus::{Connection, block_on};

pub(super) fn pair(connection: &Connection, path: &str) -> zbus::Result<()> {
    block_on(async {
        bluez::device_call(connection, path, "Pair").await?;
        bluez::set_trusted(connection, path, true).await?;
        bluez::device_call(connection, path, "Connect").await
    })
}

pub(super) fn finished(asked: &Mutex<Asked>, path: &str) {
    // A pairing that ended takes its code card with it.
    let mut asked = lock(asked);
    if asked.current.as_ref().is_some_and(|ask| ask.device == path) {
        asked.clear();
    }
}

#[cfg(test)]
#[path = "pairing_test.rs"]
mod tests;
