use futures::channel::oneshot;
use tracing::debug;

use super::{
    Tray,
    sni::{Command, PIN_ROW},
};
use crate::panel::Ui;

impl Tray {
    pub(super) fn open_menu(&self, key: String, anchor: f32, ui: &mut dyn Ui) {
        if ui.menu_open_for(&key) {
            ui.close_menu();
            return;
        }
        debug!(item = key, "opening the tray menu");
        let (reply, response) = oneshot::channel();
        self.send(Command::Menu(key.clone(), reply));
        ui.menu_when_ready(key.clone(), response, anchor, self.picker(key));
    }

    /// What picking an entry of the item `key`'s menu does: island's own row pins or unpins it,
    /// the app's own go to the app.
    pub(super) fn picker(&self, key: String) -> Box<dyn Fn(i32)> {
        let tray = self.clone();
        Box::new(move |id| {
            tray.send(if id == PIN_ROW {
                Command::Pin(key.clone())
            } else {
                Command::Click(key.clone(), id)
            });
        })
    }
}
