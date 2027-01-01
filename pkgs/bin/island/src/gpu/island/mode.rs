use std::{
    any::Any,
    collections::HashMap,
    time::{Duration, Instant},
};

use super::state::Island;
use crate::{
    bar::{self},
    control::Switch,
    features::{self},
    gpu::{menu::Menu, panel::Built},
    stage::{BAR_BACK, COLLAPSED_LAYER, Grab, Mode, Panel, WORDS},
};

/// The longest the droplets over a fullscreen window take the pointer for one ask, in case the
/// key that asked is let go unseen.
const REACH_MOST: Duration = Duration::from_secs(10);

impl Island {
    pub fn set_mode(&mut self, mode: Mode) {
        let mode = self.stage.resolved(mode);
        if self.stage.mode == mode {
            return;
        }
        self.wheels.clear();
        self.panel_watch = None;
        self.tip = None;
        self.leave_at = None;
        self.held = None;
        self.pressed = None;
        if let Some(previous) = self.stage.closing.take()
            && mode != Mode::Open(Panel::Feature(previous))
        {
            self.stage
                .update_local(previous, |local| local.panel_closed());
        }
        if let Mode::Open(Panel::Feature(name)) = self.stage.mode {
            self.stage.closing = Some(name);
        }
        if let (Mode::Open(from), Mode::Open(to)) = (self.stage.mode, mode)
            && let (Some(from_tab), Some(to_tab)) = (bar::tab_index(from), bar::tab_index(to))
        {
            self.stage
                .morph
                .slide(from.layer(), to.layer(), to_tab > from_tab);
        }
        if mode != Mode::Collapsed {
            self.stage.clearing = false;
            self.menu = None;
            self.awaited = None;
            self.awaited_icon = None;
            self.menu_home = None;
            self.menu_leave_at = None;
        }
        if let Mode::Open(panel) = self.stage.mode {
            self.scrolled
                .insert(panel, std::mem::take(&mut self.offsets));
        }
        self.stage.folding = mode == Mode::Collapsed && self.stage.mode != Mode::Collapsed;
        if mode == Mode::Collapsed && self.stage.in_pieces() && !self.stage.fullscreen {
            self.stage.morph.layers[COLLAPSED_LAYER].retarget_at(
                1.0,
                WORDS,
                Instant::now() + BAR_BACK,
            );
        }
        self.stage.mode = mode;
        let features = self.stage.features.clone();
        if let Mode::Open(Panel::Feature(name)) = mode
            && let Some(feature) = features.get(name)
        {
            self.panel_watch = feature.panel_opened();
            self.stage.update_local(name, |local| {
                feature.local_opened(local);
                local.panel_opened();
            });
        }
        if matches!(mode, Mode::Open(Panel::Dashboard | Panel::Devices)) {
            let mut watches: Vec<Box<dyn Any>> = self
                .stage
                .features
                .iter()
                .filter_map(|feature| feature.dashboard_opened())
                .collect();
            if mode == Mode::Open(Panel::Dashboard) {
                watches.extend(
                    features::dashboard_tabs()
                        .into_iter()
                        .filter_map(|(name, _, _)| self.stage.features.get(name)?.panel_opened()),
                );
            }
            self.panel_watch = Some(Box::new(watches));
        }
        self.offsets = match mode {
            Mode::Open(panel) => self.scrolled.remove(&panel).unwrap_or_default(),
            Mode::Collapsed => HashMap::new(),
        };
        self.stale = mode != Mode::Collapsed;
        self.refresh = match mode {
            Mode::Open(Panel::Feature(name)) => features::panel_refresh(name),
            Mode::Open(Panel::Popups) => self
                .stage
                .locals
                .iter()
                .filter(|(_, local)| local.popup())
                .filter_map(|(name, _)| features::panel_refresh(name))
                .min(),
            _ => None,
        };
        let shown = mode == Mode::Open(Panel::Popups);
        for (_, local) in &mut self.stage.locals {
            local.popup_shown(shown);
        }
        self.last_frame.get_or_insert_with(Instant::now);
        self.dirty = true;
    }

    pub fn toggle(&mut self, panel: Panel) -> bool {
        let open = self.stage.mode != Mode::Open(panel);
        self.set_mode(if open {
            Mode::Open(panel)
        } else {
            Mode::Collapsed
        });
        open
    }

    pub(super) fn active_built(&self) -> Option<&Built> {
        self.built.get(&self.stage.active_layer()?)
    }

    /// Shows `view` of it if it stays open. Whether it is open after.
    pub fn open_panel(&mut self, panel: Panel, view: Option<&str>, toggle: bool) -> bool {
        let open = if toggle {
            self.toggle(panel)
        } else {
            self.set_mode(Mode::Open(panel));
            true
        };
        if let (Some(view), Panel::Feature(feature), true) = (view, panel, open) {
            self.stage.update_local(feature, |local| local.show(view));
            self.local_changed(feature);
        }
        open
    }

    /// What it needs covers over the outputs for.
    pub fn grab(&self) -> Grab {
        self.stage
            .grab(self.menu.as_ref().is_some_and(Menu::is_open))
    }

    /// Lets the droplets kept over a fullscreen window take the pointer, or lets it through them
    /// again; whether they take it now.
    pub fn reach(&mut self, switch: Switch) -> bool {
        let now = Instant::now();
        let reaching = switch.apply(self.reaching(now));
        self.reach_until = reaching.then(|| now + REACH_MOST);
        self.dirty = true;
        reaching
    }

    pub(super) fn reaching(&self, now: Instant) -> bool {
        self.reach_until.is_some_and(|until| until > now)
    }

    pub fn dismiss(&mut self) {
        self.close_menu();
        self.set_mode(Mode::Collapsed);
    }

    /// A click off the island while it holds the clicks or keys: a panel worked in lets go of the
    /// keyboard and stays, anything else closes.
    pub fn pressed_outside(&mut self) {
        let open = match self.stage.mode {
            Mode::Open(Panel::Feature(name)) if features::stays_open(name) => Some(name),
            _ => None,
        };
        match open {
            Some(name) if self.menu.as_ref().is_none_or(|menu| !menu.is_open()) => {
                self.stage.update_local(name, |local| local.let_go());
                self.dirty = true;
            }
            _ => self.dismiss(),
        }
    }
}
