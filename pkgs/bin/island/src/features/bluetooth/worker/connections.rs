use super::super::agent::Asked;
use super::super::bluez;
use super::super::runtime::Request;
use super::super::state::Busy;
use super::pairing;
use super::world::World;
use crate::sync::lock;
use futures::channel::mpsc::UnboundedSender;
use std::sync::Mutex;
use std::thread;
use tracing::{debug, warn};
use zbus::{Connection, block_on};

impl World {
    /// Runs a slow call to BlueZ on its own thread, and says when it is done.
    fn slow(
        &mut self,
        connection: &Connection,
        sender: &UnboundedSender<Request>,
        path: String,
        busy: Busy,
        call: impl FnOnce(&Connection, &str) -> zbus::Result<()> + Send + 'static,
    ) {
        self.busy.insert(path.clone(), busy);
        let (connection, sender) = (connection.clone(), sender.clone());
        let spawned = thread::Builder::new()
            .name("island-bluetooth-call".into())
            .spawn(move || {
                if let Err(error) = call(&connection, &path) {
                    warn!(device = path, "BlueZ refused: {error}");
                }
                let _ = sender.unbounded_send(Request::Done(path));
            });
        if let Err(error) = spawned {
            warn!("cannot start a Bluetooth call: {error}");
        }
    }

    pub(super) async fn handle(
        &mut self,
        connection: &Connection,
        sender: &UnboundedSender<Request>,
        asked: &Mutex<Asked>,
        request: Request,
    ) {
        debug!(?request, "bluetooth request");
        let adapter = self.adapter_path();
        let result = match request {
            Request::Power(on) => match &adapter {
                Some(adapter) => {
                    let on = on.unwrap_or(!self.state.powered);
                    bluez::set_adapter(connection, adapter, "Powered", on).await
                }
                None => Ok(()),
            },
            Request::Scan => self.scan(connection, sender).await,
            Request::StopScan(generation) => self.stop_scan(connection, generation).await,
            Request::Visible => self.visible(connection).await,
            Request::Connect(path) => {
                self.slow(
                    connection,
                    sender,
                    path,
                    Busy::Connecting,
                    |connection, path| block_on(bluez::device_call(connection, path, "Connect")),
                );
                Ok(())
            }
            Request::Disconnect(path) => {
                self.slow(
                    connection,
                    sender,
                    path,
                    Busy::Disconnecting,
                    |connection, path| block_on(bluez::device_call(connection, path, "Disconnect")),
                );
                Ok(())
            }
            Request::Pair(path) => {
                self.slow(connection, sender, path, Busy::Pairing, pairing::pair);
                Ok(())
            }
            Request::Trust(path, trusted) => bluez::set_trusted(connection, &path, trusted).await,
            Request::Forget(path) => match &adapter {
                Some(adapter) => bluez::remove(connection, adapter, &path).await,
                None => Ok(()),
            },
            Request::Answer(id, yes) => {
                lock(asked).answer(id, yes);
                Ok(())
            }
            Request::Done(path) => {
                self.busy.remove(&path);
                pairing::finished(asked, &path);
                Ok(())
            }
            Request::Refresh => Ok(()),
        };
        if let Err(error) = result {
            warn!("BlueZ refused: {error}");
        }
    }
}
