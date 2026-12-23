use std::{rc::Rc, time::Instant};

use uuid::Uuid;

use super::state::Island;
use crate::{
    config::{Bar, Look, Widget},
    gpu::menu::Menu,
    stage::{COLLAPSED_LAYER, CONTENT_OUT, Mode, Panel},
    wm::Snapshot,
};

impl Island {
    pub fn set_output_name(&mut self, name: &str) {
        self.stage.display = Some(Uuid::new_v5(&Uuid::NAMESPACE_DNS, name.as_bytes()));
        self.stage.monitor_stale = true;
    }

    pub(super) fn forget_widgets_of(&mut self, name: &str) {
        let Some(feature) = self.stage.features.get(name) else {
            return;
        };
        for widget in feature.widgets() {
            self.cache.remove(&Widget(widget));
        }
    }

    /// Everything is made again, as something besides a feature's state changed, such as a picture
    /// made off the main thread or a setting.
    pub fn redraw(&mut self) {
        self.forget_widgets();
        self.stale = true;
    }

    /// Drawn as `look` says from now on.
    pub fn set_look(&mut self, look: Look) {
        if look.glow <= 0.0 {
            self.aura.put_out();
        }
        self.look = look;
        self.region = None;
        self.aura_shown = None;
        self.last_frame.get_or_insert_with(Instant::now);
        self.redraw();
    }

    pub fn set_layout(&mut self, layout: Rc<Bar>) {
        for widget in self.stage.set_layout(layout) {
            self.carried.remove(&widget);
            self.widget_texts.remove(&widget);
            self.cache.remove(&widget);
        }
        self.last_frame.get_or_insert_with(Instant::now);
        self.redraw();
    }

    pub fn forget_widgets(&mut self) {
        self.cache.clear();
        self.dirty = true;
    }

    pub fn feature_changed(&mut self, name: &'static str) {
        tracing::trace!(target: "island::frames", feature = name, "feature changed");
        self.forget_widgets_of(name);
        self.stage.sync_local(name);
        self.stage.sync_held();
        self.note_change(name);
        self.sync_popups();
        self.dirty = true;
    }

    /// A panel showing `name` is drawn again, as what it reads, such as levels, moved.
    pub fn panel_moved(&mut self, name: &'static str) {
        if !self.stage.shows_local(name) {
            return;
        }
        tracing::trace!(target: "island::frames", feature = name, "panel moved");
        self.note_change(name);
        self.dirty = true;
    }

    pub(super) fn note_change(&mut self, name: &'static str) {
        if self.stage.mode != Mode::Collapsed {
            self.changed.insert(name);
        }
    }

    pub fn feature_live(&mut self, name: &'static str) {
        let live = self
            .stage
            .features
            .get(name)
            .map_or(&[][..], |feature| feature.live_widgets());
        if self.stage.fullscreen
            && !live
                .iter()
                .any(|widget| self.stage.perched.contains(widget))
        {
            return;
        }
        tracing::trace!(target: "island::frames", feature = name, "feature live");
        let mut seen = self.stage.mode == Mode::Collapsed
            || self.stage.morph.layers[COLLAPSED_LAYER].value() > 0.001;
        for widget in live {
            self.cache.remove(&Widget(widget));
            seen |= self.stage.droplets.contains(widget);
        }
        if seen {
            self.dirty = true;
        }
    }

    /// Shows the pop-ups once any has something, and takes them away once none has.
    pub fn local_changed(&mut self, name: &'static str) {
        tracing::trace!(target: "island::frames", feature = name, "local changed");
        self.forget_widgets_of(name);
        self.note_change(name);
        self.sync_popups();
        self.dirty = true;
    }

    /// A pop-up taking the island to the middle of the screen takes it from whatever is open.
    pub(super) fn sync_popups(&mut self) {
        let waiting = self.stage.popup_waiting();
        let centered = self.stage.stance().centered();
        if centered {
            self.close_menu();
        }
        match self.stage.mode {
            Mode::Collapsed if waiting && !self.menu.as_ref().is_some_and(Menu::is_open) => {
                self.set_mode(Mode::Open(Panel::Popups));
            }
            Mode::Open(Panel::Popups) if !waiting => self.set_mode(Mode::Collapsed),
            Mode::Open(panel) if panel != Panel::Popups && waiting && centered => {
                self.set_mode(Mode::Open(Panel::Popups));
            }
            Mode::Open(Panel::Popups) => self.stale = true,
            _ => {}
        }
        self.last_frame.get_or_insert_with(Instant::now);
    }

    pub fn set_workspaces(&mut self, snapshot: Snapshot) {
        self.stage.workspaces = Some(snapshot);
        self.stage.monitor_stale = true;
        self.dirty = true;
    }

    pub(super) fn sync_monitor(&mut self) {
        if !self.stage.monitor_stale {
            return;
        }
        self.stage.monitor_stale = false;
        let monitor = self.stage.monitor().cloned();
        let was_fullscreen = self.stage.fullscreen;
        self.stage.fullscreen = monitor.as_ref().is_some_and(|monitor| monitor.fullscreen);
        if self.stage.fullscreen {
            self.close_menu();
            if !was_fullscreen && self.stage.mode == Mode::Collapsed {
                self.stage.folding = false;
                if self.stage.morph.w.value() >= 1.0 || !self.bubble.is_empty() {
                    self.stage.clearing = true;
                    self.stage.perched.clear();
                    self.stage.perches.clear();
                }
                self.stage.morph.layers[COLLAPSED_LAYER].retarget(0.0, CONTENT_OUT);
            }
        } else {
            self.stage.clearing = false;
            self.stage.perched.clear();
            self.stage.perches.clear();
        }
        self.stage.sync_locals(monitor.as_ref());
        self.stage.sync_held();
        if self.stage.mode == Mode::Collapsed {
            self.retarget();
        }
        self.last_frame.get_or_insert_with(Instant::now);
        self.cache.clear();
    }
}
