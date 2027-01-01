//! A running feature: its [`Instance`], [`AnyFeature`] to reach it without knowing which it is, and
//! starting one.

use std::{any::Any, cell::RefCell, path::PathBuf, rc::Rc};

use futures::{
    StreamExt,
    channel::mpsc::{UnboundedReceiver, unbounded},
    future::ready,
    stream::{LocalBoxStream, SelectAll},
};
use tracing::debug;

use super::{
    AnyLocal, Battery, Dashboard, Feed, Frontend, IslandInfo, Islands, Local, Outcome, PanelCx,
    Suggestion, Surface, WidgetCx, battery, feature::widgets_of, owner,
};
use crate::{
    bar_widget::BarWidget,
    components::pieces::Piece,
    config::Battery as BatterySettings,
    control::{Reply, Row},
    key::{Key, Modifier},
    panel::{Block, Mark, PanelView},
    rim::Rim,
    sync::{Watchers, Watching},
};

/// Something a feature sent, ready for the frontend to apply.
pub type Arrival = Box<dyn FnOnce(&mut dyn Frontend)>;

/// What every feature sends, as one stream.
pub type Arrivals = SelectAll<LocalBoxStream<'static, Arrival>>;

pub struct Instance<F: Surface> {
    pub(super) feature: F,
    /// Shared with the snapshots islands hold, so taking one copies nothing.
    state: RefCell<Rc<F::State>>,
    live: RefCell<Vec<f32>>,
    /// Shared with its feed, which measures the levels only while they are wanted.
    live_wanted: Watchers,
    wanting: RefCell<Option<Watching>>,
}

impl<F: Surface> Instance<F> {
    fn new(feature: F) -> Self {
        Self {
            feature,
            state: RefCell::new(Rc::new(F::initial())),
            live: RefCell::default(),
            live_wanted: Watchers::default(),
            wanting: RefCell::default(),
        }
    }

    fn want_live(&self, wanted: bool) {
        let mut wanting = self.wanting.borrow_mut();
        if !wanted {
            *wanting = None;
            self.live.take();
        } else if wanting.is_none() {
            *wanting = Some(self.live_wanted.watch(|| {}));
        }
    }

    fn set_state(&self, state: F::State, frontend: &mut dyn Frontend) {
        if **self.state.borrow() == state {
            return;
        }
        let osd = F::osd(&self.state.borrow(), &state);
        self.state.replace(Rc::new(state));
        if let Some(osd) = osd {
            Islands::<F::Local>::new(F::NAME, frontend).update_all(|local| local.osd(osd.clone()));
        }
        frontend.changed(F::NAME);
    }

    fn set_live(&self, live: Vec<f32>, frontend: &mut dyn Frontend) {
        // Sent before the worker heard they are no longer wanted.
        if self.wanting.borrow().is_none() {
            return;
        }
        self.live.replace(live);
        frontend.live(F::NAME);
    }

    fn panel_moved(&self, (): (), frontend: &mut dyn Frontend) {
        frontend.panel_moved(F::NAME);
    }

    fn event(&self, event: F::Event, frontend: &mut dyn Frontend) {
        self.feature
            .event(event, &mut Islands::new(F::NAME, frontend));
    }
}

pub(super) fn instance<F: Surface>(instance: &Option<Rc<dyn Any>>) -> Option<Rc<Instance<F>>> {
    instance.clone()?.downcast().ok()
}

pub trait AnyFeature {
    fn name(&self) -> &'static str;
    fn widgets(&self) -> Vec<&'static str>;
    fn live_widgets(&self) -> &'static [&'static str];
    fn want_live(&self, wanted: bool);
    fn reload(&self, settings: Option<&toml::Value>);
    fn icons_changed(&self);
    /// On the island whose part of it is `local`.
    fn present(&self, widget: &str, local: Option<&dyn AnyLocal>) -> bool;
    /// Kept by island so a folding widget can still draw what it last showed.
    fn snapshot(&self) -> Rc<dyn Any>;
    fn rest_width(&self, widget: &str, spacing: f32) -> f32;
    fn widget(&self, widget: &str, snapshot: &dyn Any, w: &mut WidgetCx<'_>) -> Option<BarWidget>;
    fn glow(&self) -> Option<Vec<f32>>;
    fn rims(&self, local: &dyn AnyLocal) -> Vec<Rim>;
    fn rim_scrolled(&self, delta: f32);
    fn panel<'a>(&self, p: &mut PanelCx<'a>) -> Option<PanelView>;
    fn row_icons(&self) -> Vec<PathBuf>;
    fn panel_opened(&self) -> Option<Box<dyn Any>>;
    fn local_opened(&self, local: &mut dyn AnyLocal);
    fn dashboard_opened(&self) -> Option<Box<dyn Any>>;
    fn popup<'a>(&self, p: &mut PanelCx<'a>) -> Option<PanelView>;
    fn pieces<'a>(&self, p: &mut PanelCx<'a>) -> Vec<Piece>;
    fn elapse(&self, local: &mut dyn AnyLocal, hovered: bool);
    fn pointer(&self, local: &mut dyn AnyLocal, over: bool);
    fn follows_pointer(&self) -> bool;
    fn lead(&self, local: &dyn AnyLocal, mood: Option<&str>) -> Option<Mark>;
    fn dashboard_order(&self) -> u8;
    fn dashboard(&self, p: &mut PanelCx<'_>) -> Dashboard;
    fn device_cards(&self, p: &mut PanelCx<'_>) -> Vec<Block>;
    fn batteries(&self) -> Vec<Battery>;
    fn suggestion(&self) -> Option<Suggestion>;
    fn inhibits_idle(&self) -> bool;
    fn command(&self, args: &[&str]) -> Reply;
    fn status(&self) -> Vec<Row>;
    fn key(&self, local: &mut dyn AnyLocal, keystroke: &Key) -> Outcome;
    fn released(&self, local: &mut dyn AnyLocal, modifier: Modifier) -> Outcome;
    fn new_local(&self, island: &IslandInfo<'_>) -> Box<dyn AnyLocal>;
    fn sync_local(&self, local: &mut dyn AnyLocal, island: &IslandInfo<'_>, animate: bool);
}

impl<F: Surface> AnyFeature for Rc<Instance<F>> {
    fn name(&self) -> &'static str {
        F::NAME
    }

    fn widgets(&self) -> Vec<&'static str> {
        widgets_of::<F>().collect()
    }

    fn live_widgets(&self) -> &'static [&'static str] {
        F::LIVE
    }

    fn want_live(&self, wanted: bool) {
        Instance::want_live(self, wanted);
    }

    fn reload(&self, settings: Option<&toml::Value>) {
        debug!(feature = F::NAME, "settings changed");
        self.feature.reload(settings);
    }

    fn icons_changed(&self) {
        self.feature.icons_changed();
    }

    fn present(&self, widget: &str, local: Option<&dyn AnyLocal>) -> bool {
        let state = self.state.borrow();
        match local.and_then(|local| local.as_any().downcast_ref::<F::Local>()) {
            Some(local) => F::present_on(widget, &state, local),
            None => F::present(widget, &state),
        }
    }

    fn snapshot(&self) -> Rc<dyn Any> {
        self.state.borrow().clone()
    }

    fn rest_width(&self, widget: &str, spacing: f32) -> f32 {
        F::rest_width(widget, spacing)
    }

    fn widget(&self, widget: &str, snapshot: &dyn Any, w: &mut WidgetCx<'_>) -> Option<BarWidget> {
        let state = snapshot.downcast_ref::<F::State>()?;
        w.instance = Some(self.clone());
        w.live = self.live.borrow().clone();
        self.feature.widget(widget, state, w)
    }

    fn glow(&self) -> Option<Vec<f32>> {
        F::glow(&self.state.borrow(), &self.live.borrow()).map(<[f32]>::to_vec)
    }

    fn rims(&self, local: &dyn AnyLocal) -> Vec<Rim> {
        let local = local.as_any().downcast_ref::<F::Local>();
        local.map_or_else(Vec::new, |local| F::rims(&self.state.borrow(), local))
    }

    fn rim_scrolled(&self, delta: f32) {
        self.feature.rim_scrolled(delta);
    }

    fn panel<'a>(&self, p: &mut PanelCx<'a>) -> Option<PanelView> {
        F::PANEL?;
        p.instance = Some(self.clone());
        self.feature.panel(&self.state.borrow(), p)
    }

    fn row_icons(&self) -> Vec<PathBuf> {
        F::row_icons(&self.state.borrow())
    }

    fn panel_opened(&self) -> Option<Box<dyn Any>> {
        self.feature.panel_opened()
    }

    fn local_opened(&self, local: &mut dyn AnyLocal) {
        if let Some(local) = local.as_any_mut().downcast_mut::<F::Local>() {
            F::local_opened(&self.state.borrow(), local);
        }
    }

    fn dashboard_opened(&self) -> Option<Box<dyn Any>> {
        self.feature.dashboard_opened()
    }

    fn popup<'a>(&self, p: &mut PanelCx<'a>) -> Option<PanelView> {
        p.instance = Some(self.clone());
        self.feature.popup(&self.state.borrow(), p)
    }

    fn pieces<'a>(&self, p: &mut PanelCx<'a>) -> Vec<Piece> {
        p.instance = Some(self.clone());
        self.feature.pieces(&self.state.borrow(), p)
    }

    fn elapse(&self, local: &mut dyn AnyLocal, hovered: bool) {
        if let Some(local) = local.as_any_mut().downcast_mut::<F::Local>() {
            self.feature.elapse(local, hovered);
        }
    }

    fn pointer(&self, local: &mut dyn AnyLocal, over: bool) {
        if let Some(local) = local.as_any_mut().downcast_mut::<F::Local>() {
            self.feature.pointer(local, over);
        }
    }

    fn follows_pointer(&self) -> bool {
        F::POINTER
    }

    fn lead(&self, local: &dyn AnyLocal, mood: Option<&str>) -> Option<Mark> {
        let local = local.as_any().downcast_ref::<F::Local>()?;
        self.feature.lead(local, mood)
    }

    fn dashboard_order(&self) -> u8 {
        F::DASHBOARD_ORDER
    }

    fn dashboard(&self, p: &mut PanelCx<'_>) -> Dashboard {
        p.instance = Some(self.clone());
        self.feature.dashboard(&self.state.borrow(), p)
    }

    fn device_cards(&self, p: &mut PanelCx<'_>) -> Vec<Block> {
        p.instance = Some(self.clone());
        self.feature.device_cards(&self.state.borrow(), p)
    }

    fn batteries(&self) -> Vec<Battery> {
        self.feature.batteries(&self.state.borrow())
    }

    fn suggestion(&self) -> Option<Suggestion> {
        self.feature.suggestion(&self.state.borrow())
    }

    fn inhibits_idle(&self) -> bool {
        F::inhibits_idle(&self.state.borrow())
    }

    fn command(&self, args: &[&str]) -> Reply {
        self.feature.reply(&self.state.borrow(), args)
    }

    fn status(&self) -> Vec<Row> {
        self.feature.status(&self.state.borrow())
    }

    fn key(&self, local: &mut dyn AnyLocal, keystroke: &Key) -> Outcome {
        let Some(local) = local.as_any_mut().downcast_mut::<F::Local>() else {
            return Outcome::Close;
        };
        self.feature.key(&self.state.borrow(), local, keystroke)
    }

    fn released(&self, local: &mut dyn AnyLocal, modifier: Modifier) -> Outcome {
        let Some(local) = local.as_any_mut().downcast_mut::<F::Local>() else {
            return Outcome::Open;
        };
        self.feature.released(&self.state.borrow(), local, modifier)
    }

    fn new_local(&self, island: &IslandInfo<'_>) -> Box<dyn AnyLocal> {
        let mut local = F::Local::default();
        F::sync_local(&self.state.borrow(), &mut local, island, false);
        Box::new(local)
    }

    fn sync_local(&self, local: &mut dyn AnyLocal, island: &IslandInfo<'_>, animate: bool) {
        if let Some(local) = local.as_any_mut().downcast_mut::<F::Local>() {
            F::sync_local(&self.state.borrow(), local, island, animate);
        }
    }
}

#[derive(Default)]
pub struct Features {
    pub(super) all: Vec<Rc<dyn AnyFeature>>,
    /// Alerts of every feature's batteries running low, once asked to.
    alerts: RefCell<Option<battery::Monitor>>,
}

impl Features {
    #[cfg(test)]
    pub(super) fn new(all: Vec<Rc<dyn AnyFeature>>) -> Self {
        Self {
            all,
            alerts: RefCell::default(),
        }
    }

    /// `all` running in place of these. The battery alerts move to them.
    pub(super) fn replaced_by(&self, all: Vec<Rc<dyn AnyFeature>>) -> Self {
        Self {
            all,
            alerts: RefCell::new(self.alerts.take()),
        }
    }

    pub(super) fn shared(&self, name: &str) -> Option<Rc<dyn AnyFeature>> {
        self.all
            .iter()
            .find(|feature| feature.name() == name)
            .cloned()
    }

    pub fn get(&self, name: &str) -> Option<&dyn AnyFeature> {
        self.all
            .iter()
            .find(|feature| feature.name() == name)
            .map(|feature| &**feature)
    }

    /// Every running feature's rows for `island ctl`'s overview, in the registry's order.
    pub fn status(&self) -> Vec<Row> {
        self.all
            .iter()
            .flat_map(|feature| feature.status())
            .collect()
    }

    pub fn batteries(&self) -> Vec<Battery> {
        self.all
            .iter()
            .flat_map(|feature| feature.batteries())
            .collect()
    }

    /// Alerts when a battery runs low, and draws it so, as `settings` say, from now on.
    pub fn alert_batteries(&self, settings: BatterySettings) {
        battery::set_low(settings.low);
        let mut alerts = self.alerts.borrow_mut();
        match alerts.as_mut() {
            Some(alerts) => alerts.configure(settings),
            None => *alerts = Some(battery::Monitor::new(settings)),
        }
        drop(alerts);
        self.changed();
    }

    /// Some feature's state changed.
    pub fn changed(&self) {
        if let Some(alerts) = self.alerts.borrow_mut().as_mut() {
            alerts.update(self);
        }
    }

    pub fn owning(&self, widget: &str) -> Option<&dyn AnyFeature> {
        self.get(owner(widget)?)
    }

    pub fn iter(&self) -> impl Iterator<Item = &dyn AnyFeature> {
        self.all.iter().map(|feature| &**feature)
    }
}

/// What `instance` is sent, until it stops: this alone does not keep it running.
fn arriving<F: Surface, T: 'static>(
    instance: &Rc<Instance<F>>,
    sent: UnboundedReceiver<T>,
    apply: fn(&Instance<F>, T, &mut dyn Frontend),
) -> LocalBoxStream<'static, Arrival> {
    let instance = Rc::downgrade(instance);
    sent.scan((), move |(), value| {
        ready(instance.upgrade().map(|instance| -> Arrival {
            Box::new(move |frontend| apply(&instance, value, frontend))
        }))
    })
    .boxed_local()
}

pub(super) fn start_one<F: Surface>(
    settings: Option<toml::Value>,
    arrivals: &mut Arrivals,
) -> Rc<dyn AnyFeature> {
    let (sender, states) = unbounded();
    let (events, arrived) = unbounded();
    let mut feed = Feed::new(F::NAME, sender);
    let (moved, moves) = unbounded();
    feed.events = Some(events);
    feed.moved = Some(moved);
    feed.settings = settings;
    let levels = (!F::LIVE.is_empty()).then(|| {
        let (sender, levels) = unbounded();
        feed.live = Some(sender);
        levels
    });
    let live_wanted = feed.live_wanted().clone();
    let instance = Rc::new(Instance {
        live_wanted,
        ..Instance::new(F::start(feed))
    });
    if let Some(levels) = levels {
        arrivals.push(arriving(&instance, levels, Instance::set_live));
    }
    arrivals.push(arriving(&instance, states, Instance::set_state));
    arrivals.push(arriving(&instance, arrived, Instance::event));
    arrivals.push(arriving(&instance, moves, Instance::panel_moved));
    debug!(feature = F::NAME, "feature started");
    Rc::new(instance)
}

#[cfg(test)]
#[path = "instance_test.rs"]
mod tests;
