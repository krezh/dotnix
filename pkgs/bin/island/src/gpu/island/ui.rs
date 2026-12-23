use std::time::Instant;

use futures::channel::oneshot;

use super::state::{Awaited, Island};
use crate::{
    compositor,
    features::AnyLocal,
    menu::MenuNode,
    panel::{Handler, Ui},
    stage::{COLLAPSED_H, Mode, Panel},
};

const MENU_GAP: f32 = 6.0;

pub(super) struct IslandUi<'a> {
    pub(super) island: &'a mut Island,
}

impl Ui for IslandUi<'_> {
    fn run(&mut self, handler: &Handler) {
        handler(self);
    }

    fn open(&mut self, panel: Panel) {
        self.island.set_mode(Mode::Open(panel));
    }

    fn toggle(&mut self, panel: Panel) {
        self.island.toggle(panel);
    }

    fn open_named(&mut self, name: &str, view: Option<&str>, toggle: bool) {
        if let Some(panel) = Panel::parse(name) {
            self.island.open_panel(panel, view, toggle);
        }
    }

    fn collapse(&mut self) {
        self.island.set_mode(Mode::Collapsed);
    }

    fn stop_propagation(&mut self) {
        self.island.stopped = true;
    }

    fn below_bar(&self, x: f32) -> Option<(i32, i32)> {
        let monitor = self.island.stage.monitor()?;
        let (left, top) = compositor::backend()
            .and_then(|backend| backend.surface_origin(&monitor.name))
            .unwrap_or((monitor.x, monitor.y));
        let (shift, _) = self.island.stand.shift(self.island.scale);
        let y = self.island.look.top + COLLAPSED_H + MENU_GAP;
        Some((left + (x + shift).round() as i32, top + y.round() as i32))
    }

    fn menu_open_for(&self, source: &str) -> bool {
        self.island
            .menu
            .as_ref()
            .is_some_and(|menu| menu.is_open() && menu.source == source)
    }

    fn close_menu(&mut self) {
        self.island.close_menu();
    }

    fn menu_when_ready(
        &mut self,
        source: String,
        response: oneshot::Receiver<Option<MenuNode>>,
        anchor: f32,
        pick: Box<dyn Fn(i32)>,
    ) {
        self.island.awaited = Some(Awaited {
            source,
            response,
            anchor,
            pick,
            home: self.island.pressing,
        });
    }

    fn hang_icons(&mut self, source: String, anchor: f32) {
        self.island.hang_icons(source, anchor);
    }

    fn update_local(&mut self, name: &'static str, action: &mut dyn FnMut(&mut dyn AnyLocal)) {
        self.island.stage.update_local(name, action);
        self.island.local_changed(name);
    }

    fn move_local(&mut self, name: &'static str, action: &mut dyn FnMut(&mut dyn AnyLocal)) {
        self.island.stage.update_local(name, action);
        self.island.last_frame.get_or_insert_with(Instant::now);
        self.island.dirty = true;
    }
}
