use super::super::bluez;
use super::super::runtime::Request;
use super::world::World;
use crate::supervisor;
use crate::time::now;
use futures::channel::mpsc::UnboundedSender;
use std::time::Duration;
use zbus::Connection;

/// How long a scan runs before it stops by itself.
const SCAN_FOR: Duration = Duration::from_secs(30);
/// How long thor stays visible, as BlueZ counts it.
const VISIBLE_FOR: u32 = 180;

impl World {
    pub(super) async fn scan(
        &mut self,
        connection: &Connection,
        sender: &UnboundedSender<Request>,
    ) -> zbus::Result<()> {
        let adapter = self.adapter_path();
        match &adapter {
            Some(adapter) if self.state.discovering => {
                bluez::adapter_call(connection, adapter, "StopDiscovery").await
            }
            Some(adapter) => {
                self.scan += 1;
                let (generation, sender) = (self.scan, sender.clone());
                supervisor::after("island-bluetooth-scan", SCAN_FOR, move || {
                    let _ = sender.unbounded_send(Request::StopScan(generation));
                });
                bluez::adapter_call(connection, adapter, "StartDiscovery").await
            }
            None => Ok(()),
        }
    }

    pub(super) async fn stop_scan(
        &mut self,
        connection: &Connection,
        generation: u64,
    ) -> zbus::Result<()> {
        let adapter = self.adapter_path();
        match &adapter {
            Some(adapter) if generation == self.scan && self.state.discovering => {
                bluez::adapter_call(connection, adapter, "StopDiscovery").await
            }
            _ => Ok(()),
        }
    }

    pub(super) async fn visible(&mut self, connection: &Connection) -> zbus::Result<()> {
        let adapter = self.adapter_path();
        match &adapter {
            Some(adapter) if self.state.discoverable => {
                bluez::set_adapter(connection, adapter, "Discoverable", false).await
            }
            Some(adapter) => {
                self.visible_until = Some(now() + i64::from(VISIBLE_FOR));
                let timeout =
                    bluez::set_adapter(connection, adapter, "DiscoverableTimeout", VISIBLE_FOR)
                        .await;
                let pairable = bluez::set_adapter(connection, adapter, "Pairable", true).await;
                timeout
                    .and(pairable)
                    .and(bluez::set_adapter(connection, adapter, "Discoverable", true).await)
            }
            None => Ok(()),
        }
    }
}
