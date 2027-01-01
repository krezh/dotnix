//! One island's state, whatever draws it: what is open, what the pointer is over, the features'
//! parts of it, its monitor, and what each panel shows.

use std::{
    any::Any,
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
    time::Duration,
    time::Instant,
};

use uuid::Uuid;

use super::{
    COLLAPSED_H, COLLAPSED_LAYER, FOLD_SPRING, Grab, Mode, Morph, PIECE_GAP, Panel, Perches,
    Pieces, Shape, Stance,
};
use crate::{
    components::pieces::Piece,
    config,
    features::{self, AnyLocal, Features, IslandInfo, PanelCx},
    glyphs::Glyphs,
    panel::{Block, PanelView},
    panels,
    presence::Presence,
    wm::{Monitor, Snapshot},
};

const HOVER_GROW: f32 = 4.0;
/// Where the Batteries card sits among the features' cards on the overview, by their
/// [`DASHBOARD_ORDER`](features::Surface::DASHBOARD_ORDER).
const BATTERIES_ORDER: u8 = 100;

/// Kept so a feature widget can still draw while it folds away.
pub type Held = Rc<dyn Any>;

pub struct Stage {
    pub mode: Mode,
    /// A feature panel on its way out, told it has closed once it is out of sight.
    pub closing: Option<&'static str>,
    /// Whose marks the panel being shown borrowed.
    pub lent: RefCell<HashSet<String>>,
    /// The features that gave the dashboard something when it was last made.
    pub shown: RefCell<HashSet<&'static str>>,
    pub hovered: bool,
    pub fullscreen: bool,
    pub clearing: bool,
    /// Hidden by a panel closing over a fullscreen window, so it folds away whole, not fading.
    pub folding: bool,
    pub morph: Morph,
    pub features: Rc<Features>,
    pub locals: Vec<(&'static str, Box<dyn AnyLocal>)>,
    pub held: Presence<Held>,
    pub layout: Rc<config::Bar>,
    pub workspaces: Option<Snapshot>,
    pub display: Option<Uuid>,
    /// The compositor snapshot changed, so the island's monitor and the features' per-island
    /// parts need another look.
    pub monitor_stale: bool,
    /// Widgets that asked to be shown in a droplet of their own, so are not in the bar.
    pub droplets: HashSet<&'static str>,
    /// Widgets the layout keeps over a fullscreen window whose droplets are out there, so the
    /// island stands as them alone rather than hiding.
    pub perched: HashSet<&'static str>,
    /// When each of those shows whole or rests as its glyph.
    pub perches: Perches,
    /// The pop-ups, each a piece of the island's glass of its own.
    pub pieces: Pieces,
}

fn monitor_of(workspaces: Option<&Snapshot>, display: Option<Uuid>) -> Option<&Monitor> {
    let monitors = &workspaces?.monitors;
    display
        .and_then(|display| {
            monitors.iter().find(|monitor| {
                Uuid::new_v5(&Uuid::NAMESPACE_DNS, monitor.name.as_bytes()) == display
            })
        })
        .or_else(|| monitors.iter().find(|monitor| monitor.focused))
}

/// The bar's width at rest, or with the pointer on it.
pub fn collapsed_width(bar: f32, hovered: bool) -> f32 {
    if hovered { bar + 4.0 * HOVER_GROW } else { bar }
}

impl Stage {
    pub fn new(
        layout: Rc<config::Bar>,
        features: Rc<Features>,
        workspaces: Option<Snapshot>,
    ) -> Self {
        let nowhere = IslandInfo {
            monitor: None,
            snapshot: None,
            panel_open: false,
        };
        let locals = features
            .iter()
            .map(|feature| (feature.name(), feature.new_local(&nowhere)))
            .collect();
        let mut stage = Self {
            mode: Mode::Collapsed,
            closing: None,
            lent: RefCell::default(),
            shown: RefCell::default(),
            hovered: false,
            fullscreen: false,
            clearing: false,
            folding: false,
            morph: Morph::new(),
            features,
            locals,
            held: Presence::new(FOLD_SPRING),
            layout,
            monitor_stale: workspaces.is_some(),
            workspaces,
            display: None,
            droplets: HashSet::new(),
            perched: HashSet::new(),
            perches: Perches::default(),
            pieces: Pieces::new(),
        };
        stage.sync_held();
        stage
    }

    /// `features` run from now on: those started since get this island's own part, and the part
    /// of any stopped goes.
    pub fn run_with(&mut self, features: Rc<Features>) {
        self.features = features.clone();
        self.locals.retain(|(name, _)| features.get(name).is_some());
        let monitor = monitor_of(self.workspaces.as_ref(), self.display);
        for feature in features.iter() {
            let name = feature.name();
            if self.locals.iter().any(|(owner, _)| *owner == name) {
                continue;
            }
            let here = IslandInfo {
                monitor,
                snapshot: self.workspaces.as_ref(),
                panel_open: false,
            };
            self.locals.push((name, feature.new_local(&here)));
        }
    }

    /// The bar holds what `layout` says from now on, and nothing is kept of the widgets it
    /// leaves out, which are given back.
    pub fn set_layout(&mut self, layout: Rc<config::Bar>) -> Vec<config::Widget> {
        let before = std::mem::replace(&mut self.layout, layout);
        let gone: Vec<config::Widget> = before
            .widgets()
            .filter(|widget| !self.layout.widgets.contains(widget))
            .collect();
        for config::Widget(name) in &gone {
            self.droplets.remove(name);
            self.perched.remove(name);
            self.perches.forget(name);
        }
        self.sync_held();
        gone
    }

    /// Showing its pop-ups as pieces of glass, rather than one in the middle of the screen.
    pub fn in_pieces(&self) -> bool {
        self.mode == Mode::Open(Panel::Popups) && !self.stance().centered()
    }

    /// Nothing is open in the bar itself: over a fullscreen window the pop-ups stand without it.
    pub fn resting(&self) -> bool {
        self.mode == Mode::Collapsed || self.fullscreen && self.in_pieces()
    }

    pub fn hidden(&self) -> bool {
        self.resting() && self.fullscreen && (self.clearing || self.perched.is_empty())
    }

    /// Over a fullscreen window as only the droplets kept there, which the pointer passes
    /// through.
    pub fn perching(&self) -> bool {
        self.resting() && self.fullscreen && !self.clearing && !self.perched.is_empty()
    }

    /// Hidden as the bar was, so it fades with the bar's layer.
    pub fn fading(&self) -> bool {
        self.hidden() && !self.folding
    }

    /// Hidden and done fading away, so nothing of it shows over the fullscreen window and it can
    /// sit beneath it.
    pub fn sunk(&self) -> bool {
        self.mode == Mode::Collapsed
            && self.hidden()
            && self.morph.is_settled()
            && self.pieces.is_empty()
    }

    /// Whether what is open shows anything of `name`'s part, so changes when it moves.
    pub fn shows_local(&self, name: &str) -> bool {
        match self.mode {
            Mode::Collapsed => false,
            Mode::Open(Panel::Dashboard | Panel::Devices) => true,
            Mode::Open(Panel::Popups) => self.local(name).is_some_and(|local| local.popup()),
            Mode::Open(Panel::Feature(open)) => open == name || self.lent.borrow().contains(name),
        }
    }

    /// Whether a change to `name` can change what is open: the dashboard shows only the features
    /// that give it something, and one that gave nothing is asked again.
    pub fn shows_feature(&self, name: &str, glyphs: &Glyphs) -> bool {
        if !matches!(self.mode, Mode::Open(Panel::Dashboard | Panel::Devices)) {
            return self.shows_local(name);
        }
        let lent = self.lent.borrow().contains(name);
        let shown = self.shown.borrow().contains(name);
        if lent || shown {
            return true;
        }
        let Some(feature) = self.features.get(name) else {
            return false;
        };
        if self.mode == Mode::Open(Panel::Devices) {
            let redraw = Cell::new(None);
            return !feature
                .device_cards(&mut self.panel_cx(name, glyphs, &redraw))
                .is_empty();
        }
        if feature.dashboard_order() == u8::MAX {
            return !feature.batteries().is_empty();
        }
        let redraw = Cell::new(None);
        !feature.batteries().is_empty()
            || !feature
                .dashboard(&mut self.panel_cx(name, glyphs, &redraw))
                .is_empty()
    }

    pub fn update_local(&mut self, name: &str, action: impl FnOnce(&mut dyn AnyLocal)) {
        if let Some((_, local)) = self.locals.iter_mut().find(|(owner, _)| *owner == name) {
            action(&mut **local);
        }
    }

    pub fn local(&self, name: &str) -> Option<&dyn AnyLocal> {
        self.locals
            .iter()
            .find(|(owner, _)| *owner == name)
            .map(|(_, local)| &**local)
    }

    pub fn popup_waiting(&self) -> bool {
        self.locals.iter().any(|(_, local)| local.popup())
    }

    /// Where the features have the island stand, the one taking the most of the screen winning.
    pub fn stance(&self) -> Stance {
        self.locals
            .iter()
            .map(|(_, local)| local.stance())
            .fold(Stance::Bar, Stance::over)
    }

    pub fn next_due(&self) -> Option<Instant> {
        self.locals
            .iter()
            .filter_map(|(_, local)| local.due())
            .min()
    }

    /// Tells every feature whose time came, and gives their names.
    pub fn elapse(&mut self, now: Instant) -> Vec<&'static str> {
        let features = self.features.clone();
        let mut elapsed = Vec::new();
        for (name, local) in &mut self.locals {
            if local.due().is_some_and(|at| at <= now)
                && let Some(feature) = features.get(name)
            {
                feature.elapse(&mut **local, self.hovered);
                elapsed.push(*name);
            }
        }
        elapsed
    }

    /// The features whose panels change with it.
    pub fn set_pointer(&mut self, hovered: bool) -> Vec<&'static str> {
        self.hovered = hovered;
        let features = self.features.clone();
        let mut changed = Vec::new();
        for (name, local) in &mut self.locals {
            local.pointer(hovered);
            if let Some(feature) = features.get(name) {
                feature.pointer(&mut **local, hovered);
                if feature.follows_pointer() {
                    changed.push(feature.name());
                }
            }
        }
        changed
    }

    /// Collapsing shows the pop-ups instead while any is waiting.
    pub fn resolved(&self, mode: Mode) -> Mode {
        match mode {
            Mode::Collapsed if self.popup_waiting() => Mode::Open(Panel::Popups),
            mode => mode,
        }
    }

    pub fn grab(&self, menu_open: bool) -> Grab {
        let wants_keys = |panel: Panel| {
            panel.takes_keyboard()
                && match panel {
                    Panel::Feature(name) => self.local(name).is_none_or(|local| local.keyboard()),
                    _ => true,
                }
        };
        if matches!(self.mode, Mode::Open(panel) if wants_keys(panel)) {
            Grab::Keyboard
        } else if menu_open {
            Grab::Clicks
        } else {
            Grab::None
        }
    }

    pub fn panel_shape(&self, kind: Panel) -> Option<Shape> {
        self.morph.frozen[kind.layer()].map(|(_, shape)| shape)
    }

    pub fn active_layer(&self) -> Option<usize> {
        match self.mode {
            Mode::Collapsed if self.hidden() => None,
            Mode::Collapsed => Some(COLLAPSED_LAYER),
            Mode::Open(kind) => Some(kind.layer()),
        }
    }

    /// `bar` is the bar's width at rest, once it is known.
    pub fn desired_shape(&self, bar: Option<f32>) -> Option<Shape> {
        match self.mode {
            _ if self.hidden() => Some(Shape { w: 0.0, h: 0.0 }),
            // Never narrower than tall, so one resting as its glyph is round.
            _ if self.perching() => bar.map(|bar| Shape {
                w: bar.max(COLLAPSED_H),
                h: COLLAPSED_H,
            }),
            Mode::Collapsed => bar.map(|bar| Shape {
                w: collapsed_width(bar, self.hovered),
                h: COLLAPSED_H,
            }),
            Mode::Open(_) if self.in_pieces() => self.pieces.shape(),
            Mode::Open(kind) => self.panel_shape(kind),
        }
    }

    /// Whether the island, its layers and the features' parts have stopped moving, as
    /// `local_still` judges each part.
    pub fn still(&self, local_still: impl Fn(&dyn AnyLocal) -> bool) -> bool {
        self.morph.is_settled()
            && !self.clearing
            && self.perches.is_settled()
            && (self.hidden() || self.locals.iter().all(|(_, local)| local_still(&**local)))
            && self.held.is_settled()
            && self.pieces.is_settled()
    }

    #[tracing::instrument(level = "trace", skip_all)]
    pub fn advance(&mut self, dt: f32, now: Instant) {
        self.morph.advance(dt, now);
        let drop = if self.perching() {
            COLLAPSED_H + PIECE_GAP
        } else {
            0.0
        };
        self.pieces.advance(dt, drop, now);
        for (_, local) in &mut self.locals {
            local.advance(dt, now);
        }
        self.held.advance(dt, now);
        if let Some(name) = self.closing {
            let layer = Panel::Feature(name).layer();
            if self.morph.layers[layer].value() <= 0.001 && self.morph.slides[layer].is_settled() {
                self.closing = None;
                self.update_local(name, |local| local.panel_closed());
            }
        }
    }

    /// Tells a panel still closing that it has, as everything has stopped.
    pub fn finish_closing(&mut self) {
        if let Some(name) = self.closing.take() {
            self.update_local(name, |local| local.panel_closed());
        }
    }

    /// Keeps the last state of every feature widget that has something to show, so a widget that
    /// loses its data can still be drawn while it folds away.
    pub fn sync_held(&mut self) {
        let items: Vec<(String, Held)> = self
            .layout
            .widgets()
            .filter_map(|kind| {
                let config::Widget(widget) = kind;
                if self.droplets.contains(widget) {
                    return None;
                }
                let feature = self.features.owning(widget)?;
                if !feature.present(widget, self.local(feature.name())) {
                    return None;
                }
                Some((widget.to_owned(), feature.snapshot()))
            })
            .collect();
        self.held.sync(&items, self.morph.sized);
    }

    /// The name of the output it is on, such as `DP-1`.
    pub fn output(&self) -> Option<String> {
        self.monitor().map(|monitor| monitor.name.clone())
    }

    pub fn monitor(&self) -> Option<&Monitor> {
        monitor_of(self.workspaces.as_ref(), self.display)
    }

    pub fn sync_local(&mut self, name: &'static str) {
        let animate = self.morph.sized;
        let here = IslandInfo {
            monitor: monitor_of(self.workspaces.as_ref(), self.display),
            snapshot: self.workspaces.as_ref(),
            panel_open: self.mode == Mode::Open(Panel::Feature(name)),
        };
        if let (Some(feature), Some((_, local))) = (
            self.features.get(name),
            self.locals.iter_mut().find(|(owner, _)| *owner == name),
        ) {
            feature.sync_local(&mut **local, &here, animate);
        }
    }

    pub fn sync_locals(&mut self, monitor: Option<&Monitor>) {
        let animate = self.morph.sized;
        for (name, local) in &mut self.locals {
            if let Some(feature) = self.features.get(name) {
                let here = IslandInfo {
                    monitor,
                    snapshot: self.workspaces.as_ref(),
                    panel_open: self.mode == Mode::Open(Panel::Feature(name)),
                };
                feature.sync_local(&mut **local, &here, animate);
            }
        }
    }

    fn panel_cx<'a>(
        &'a self,
        name: &str,
        glyphs: &Glyphs,
        redraw: &'a Cell<Option<Duration>>,
    ) -> PanelCx<'a> {
        let lend = move |lender: &str, mood: Option<&str>| {
            self.lent.borrow_mut().insert(lender.to_owned());
            self.features.get(lender)?.lead(self.local(lender)?, mood)
        };
        let asker = name.to_owned();
        let suggest = move || {
            self.features
                .iter()
                .filter(|feature| feature.name() != asker)
                .filter_map(|feature| {
                    let suggestion = feature.suggestion()?;
                    self.lent.borrow_mut().insert(feature.name().to_owned());
                    Some(suggestion)
                })
                .collect()
        };
        PanelCx::new(
            glyphs.clone(),
            self.local(name),
            redraw,
            Box::new(lend),
            Box::new(suggest),
        )
    }

    pub fn feature_panel(
        &self,
        name: &str,
        glyphs: &Glyphs,
        redraw: &Cell<Option<Duration>>,
    ) -> Option<PanelView> {
        self.features
            .get(name)?
            .panel(&mut self.panel_cx(name, glyphs, redraw))
    }

    /// The size a feature's panel is held to for the view it shows now.
    pub fn feature_panel_size(&self, name: &str) -> Option<(f32, f32)> {
        self.locals
            .iter()
            .find(|(owner, _)| *owner == name)
            .and_then(|(_, local)| local.panel_size())
    }

    /// Every pop-up as pieces, top to bottom: those that queue under the others.
    pub fn popup_pieces(&self, glyphs: &Glyphs, redraw: &Cell<Option<Duration>>) -> Vec<Piece> {
        let (queued, mut pieces): (Vec<Piece>, Vec<Piece>) = self
            .locals
            .iter()
            .filter(|(_, local)| local.popup())
            .filter_map(|(name, _)| {
                let feature = self.features.get(name)?;
                Some(feature.pieces(&mut self.panel_cx(name, glyphs, redraw)))
            })
            .flatten()
            .partition(|piece| piece.queues);
        pieces.extend(queued);
        pieces
    }

    /// The pop-ups that took the island to the middle of the screen, in one panel there.
    pub fn popups(&self, glyphs: &Glyphs, redraw: &Cell<Option<Duration>>) -> Option<PanelView> {
        let blocks: Vec<_> = self
            .locals
            .iter()
            .filter(|(_, local)| local.popup() && local.stance().centered())
            .filter_map(|(name, _)| {
                self.features
                    .get(name)?
                    .popup(&mut self.panel_cx(name, glyphs, redraw))
            })
            .flat_map(|view| view.blocks)
            .collect();
        (!blocks.is_empty()).then_some(PanelView {
            header: crate::panel::Header::None,
            blocks,
            scroll: false,
        })
    }

    /// What every running feature puts on the dashboard's overview, in their places.
    pub fn dashboard(
        &self,
        glyphs: &Glyphs,
        redraw: &Cell<Option<Duration>>,
    ) -> features::Dashboard {
        let mut features: Vec<_> = self.features.iter().collect();
        features.sort_by_key(|feature| feature.dashboard_order());
        let batteries = self.features.batteries();
        let mut all = features::Dashboard {
            warnings: panels::battery_warnings(&batteries, glyphs),
            ..features::Dashboard::default()
        };
        let mut devices_card =
            (!batteries.is_empty()).then(|| panels::devices_card(&batteries, glyphs));
        let mut shown = HashSet::new();
        for feature in features {
            if feature.dashboard_order() > BATTERIES_ORDER
                && let Some(card) = devices_card.take()
            {
                all.cards.push(card);
            }
            let part = feature.dashboard(&mut self.panel_cx(feature.name(), glyphs, redraw));
            if !part.is_empty() || !feature.batteries().is_empty() {
                shown.insert(feature.name());
            }
            all.switches.extend(part.switches);
            all.cards.extend(part.cards);
            all.warnings.extend(part.warnings);
        }
        all.cards.extend(devices_card);
        self.shown.replace(shown);
        all
    }

    /// Every connected device's card for the dashboard's Devices view.
    pub fn devices(&self, glyphs: &Glyphs, redraw: &Cell<Option<Duration>>) -> Vec<Block> {
        let mut features: Vec<_> = self.features.iter().collect();
        features.sort_by_key(|feature| feature.dashboard_order());
        let mut cards = Vec::new();
        let mut shown = HashSet::new();
        for feature in features {
            let part = feature.device_cards(&mut self.panel_cx(feature.name(), glyphs, redraw));
            if !part.is_empty() {
                shown.insert(feature.name());
            }
            cards.extend(part);
        }
        self.shown.replace(shown);
        cards
    }
}

#[cfg(test)]
#[path = "stage_test.rs"]
mod tests;
