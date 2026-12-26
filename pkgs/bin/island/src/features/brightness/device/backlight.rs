use super::{
    connector::{Connector, connector_name},
    screen::{Output, Screen},
};
use std::{
    fs,
    path::{Path, PathBuf},
};
use zbus::{Connection, block_on};

use crate::{dbus::uncached, logind, sys::read_u64};

pub(super) struct Backlight {
    device: PathBuf,
    maximum: u32,
    bus: Option<Connection>,
}

impl Backlight {
    pub(super) fn read(&self) -> Option<f32> {
        backlight_level(&self.device, self.maximum)
    }

    /// Read back the hardware step so its change event matches the value we publish.
    pub(super) fn write(&mut self, level: f32) -> Option<f32> {
        set_backlight(&self.device, self.maximum, &mut self.bus, level)?;
        self.read().or(Some(level))
    }
}

pub(super) fn find(connectors: &[Connector]) -> Option<Screen> {
    let device = fs::read_dir("/sys/class/backlight")
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .min()?;
    // Its device is the connector on some GPUs and the GPU itself on others.
    let name = fs::read_link(device.join("device"))
        .ok()
        .and_then(|link| connector_name(&link.file_name()?.to_string_lossy()))
        .or_else(|| {
            connectors
                .iter()
                .map(|connector| &connector.name)
                .find(|name| name.starts_with("eDP") || name.starts_with("LVDS"))
                .cloned()
        })
        .or_else(|| Some(device.file_name()?.to_string_lossy().into_owned()))?;
    let maximum = read_number(&device.join("max_brightness")).filter(|max| *max > 0)?;
    Some(Screen {
        name,
        model: "Built-in display".to_owned(),
        output: Output::Backlight(Backlight {
            device,
            maximum,
            bus: None,
        }),
    })
}

fn read_number(path: &Path) -> Option<u32> {
    read_u64(path)?.try_into().ok()
}

fn backlight_level(device: &Path, maximum: u32) -> Option<f32> {
    let current = read_number(&device.join("brightness"))?;
    Some(current as f32 / maximum as f32)
}

fn set_backlight(
    device: &Path,
    maximum: u32,
    bus: &mut Option<Connection>,
    level: f32,
) -> Option<()> {
    let value = (level.clamp(0.01, 1.0) * maximum as f32).round() as u32;
    let name = device.file_name()?.to_string_lossy().into_owned();
    let set = block_on(async {
        if bus.is_none() {
            *bus = Some(Connection::system().await.ok()?);
        }
        let connection = bus.clone()?;
        uncached(
            &connection,
            logind::NAME,
            logind::SESSION_PATH,
            logind::SESSION,
        )
        .await
        .ok()?
        .call_method("SetBrightness", &("backlight", name.as_str(), value))
        .await
        .ok()
    });
    if set.is_none() {
        *bus = None;
    }
    set.map(drop)
}
