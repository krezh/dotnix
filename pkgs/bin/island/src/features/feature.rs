//! What a feature is: [`Feature`], which runs without any drawing, [`Surface`], its widget and
//! panel, and each island's own part of it, [`Local`].

use std::{
    any::Any,
    path::PathBuf,
    time::{Duration, Instant},
};

use serde::de::DeserializeOwned;

use super::{Battery, Feed, Islands, Osd, PanelCx, Suggestion, WidgetCx, parse_settings};
use crate::{
    bar_widget::BarWidget,
    cli::Client,
    components::{measure::Measure, pieces::Piece},
    control::{Command, Reply, Report, Row},
    key::{Key, Modifier},
    panel::{ActionTile, Block, Mark, PanelView, Warning},
    rim::Rim,
    stage::{Panel, Stance},
    wm::{Monitor, Snapshot},
};

/// Whether a panel that takes the keyboard stays open after a key.
pub enum Outcome {
    Open,
    Close,
}

/// An icon's key and the theme names to try, in order.
pub type GlyphSpec = (&'static str, &'static [&'static str]);

/// Reads a feature's section of the config, saying what is wrong with it.
pub type Reads = fn(&toml::Value) -> Result<(), String>;

/// Checks a section by the types of the settings in `T`.
pub fn reads<T: DeserializeOwned>(section: &toml::Value) -> Result<(), String> {
    parse_settings::<T>(section).map(drop)
}

/// What runs whatever draws it: its worker, state, settings and commands.
pub trait Feature: Sized + 'static {
    const NAME: &'static str;

    type State: Clone + Default + PartialEq + Send + 'static;

    /// Sent to the islands rather than to the shared state, such as a new notification.
    type Event: Send + 'static;

    /// How its section of the config is read, such as `reads::<Settings>`; it has none unless it
    /// says so.
    const SETTINGS: Reads = |_| Err("takes no settings".to_owned());

    fn start(feed: Feed<Self::State, Self::Event>) -> Self;

    /// The config was read again and its section changed: it goes on with `settings`, checked
    /// before, or with the defaults once there are none, keeping its state.
    fn reload(&self, _settings: Option<&toml::Value>) {}

    /// The icon theme changed, so icons kept in its state are found anew.
    fn icons_changed(&self) {}

    fn initial() -> Self::State {
        Self::State::default()
    }

    /// Batteries it knows of, which its bar gauge can draw and the overview gathers with every
    /// other feature's, warning of any running low.
    fn batteries(&self, _: &Self::State) -> Vec<Battery> {
        Vec::new()
    }

    fn inhibits_idle(_: &Self::State) -> bool {
        false
    }

    /// What is going on that it knows of, such as the song playing, for the AI chat to offer to
    /// ask about.
    fn suggestion(&self, _: &Self::State) -> Option<Suggestion> {
        None
    }

    /// The `island ctl` commands it answers. `island ctl` checks them against these before they
    /// reach [`Feature::command`].
    const CONTROLS: &'static [Command] = &[];

    /// Runs one of its `CONTROLS`, and answers with what it did or, given nothing after the
    /// command's name, what the state is.
    fn command(&self, _: &Self::State, _args: &[&str]) -> Report {
        Report::default()
    }

    /// [`Feature::command`], for a feature whose answer comes only once slow work is done.
    fn reply(&self, state: &Self::State, args: &[&str]) -> Reply {
        self.command(state, args).into()
    }

    /// Its rows in `island ctl`'s overview of what island is doing.
    fn status(&self, _: &Self::State) -> Vec<Row> {
        Vec::new()
    }

    /// A top-level command of its own, such as `island ai-hook`, for a caller that waits for the
    /// running island's answer.
    const CLIENT: Option<Client> = None;

    /// Runs in the calling process with the words after the client's name; the process exits
    /// with what it returns.
    fn client(_args: &[String]) -> i32 {
        0
    }
}

/// What it shows: its widgets and panels, and each island's own part of it.
pub trait Surface: Feature {
    const GLYPHS: &'static [GlyphSpec] = &[];

    /// Each island's own part, such as icons animating in and out.
    type Local: Local + Default;

    fn panel_handle() -> Panel {
        Panel::Feature(Self::NAME)
    }

    fn event(&self, _event: Self::Event, _islands: &mut Islands<'_, Self::Local>) {}

    /// `animate` is false before the island is first laid out, so things appear in place.
    fn sync_local(
        _state: &Self::State,
        _local: &mut Self::Local,
        _island: &IslandInfo<'_>,
        _animate: bool,
    ) {
    }

    /// Empty means one widget, named after the feature.
    const WIDGETS: &'static [&'static str] = &[];

    /// False folds the widget away.
    fn present(_widget: &str, _: &Self::State) -> bool {
        true
    }

    /// [`Surface::present`] on one island, for a widget that shows on some islands only.
    fn present_on(widget: &str, state: &Self::State, _local: &Self::Local) -> bool {
        Self::present(widget, state)
    }

    fn rest_width(_widget: &str, _spacing: f32) -> f32 {
        0.0
    }

    fn widget(&self, _widget: &str, _: &Self::State, _: &mut WidgetCx<'_>) -> Option<BarWidget> {
        None
    }

    /// Live levels arrive many times a second, so they redraw only these widgets and the glow, and
    /// never re-fit the bar.
    const LIVE: &'static [&'static str] = &[];

    fn glow<'a>(_: &'a Self::State, _live: &'a [f32]) -> Option<&'a [f32]> {
        None
    }

    /// What it shows along the island's edges, when the bar's layout gives it the rim.
    fn rims(_: &Self::State, _local: &Self::Local) -> Vec<Rim> {
        Vec::new()
    }

    /// Scrolled over the bar where no widget answers, when it has the rim.
    fn rim_scrolled(&self, _delta: f32) {}

    /// A feature with a panel runs even when the layout leaves its widget out.
    const PANEL: Option<&'static str> = None;

    /// Title and place among the tabs; island's own Dashboard tab is 4.
    const TAB: Option<(&'static str, u8)> = None;

    /// Title and place among the Dashboard tab's views, for a panel that opens from it rather than
    /// from a tab of its own; the overview is 0.
    const DASHBOARD_TAB: Option<(&'static str, u8)> = None;

    /// Where what it puts on the dashboard's overview sits among every feature's, lowest first.
    const DASHBOARD_ORDER: u8 = u8::MAX;

    /// What it puts on the dashboard's overview.
    fn dashboard(&self, _: &Self::State, _: &PanelCx<'_>) -> Dashboard {
        Dashboard::default()
    }

    /// Cards this feature puts in the dashboard's Devices view.
    fn device_cards(&self, _: &Self::State, _: &PanelCx<'_>) -> Vec<Block> {
        Vec::new()
    }

    /// For content that moves without new state, such as a play position. Readings a worker takes
    /// for the panel redraw it through `Feed::panel_moved` instead, as each arrives.
    const PANEL_REFRESH: Option<Duration> = None;

    /// Holds its panel to this width and height whichever view it shows and however much is in
    /// it, scrolling what does not fit, so the island keeps still while it is worked in.
    const PANEL_SIZE: Option<(f32, f32)> = None;

    /// Its panel stays open when the pointer leaves it, closing on a click outside it, as a panel
    /// worked in rather than glanced at.
    const STAYS_OPEN: bool = false;

    fn panel_opened(&self) -> Option<Box<dyn Any>> {
        None
    }

    /// Its panel opened from something else showing: the island's own part, set by the state
    /// before any view it is opened on is shown.
    fn local_opened(_state: &Self::State, _local: &mut Self::Local) {}

    /// Held while the dashboard is open, whichever of its views shows.
    fn dashboard_opened(&self) -> Option<Box<dyn Any>> {
        None
    }

    fn panel<'a>(&self, _: &Self::State, _: &PanelCx<'a>) -> Option<PanelView> {
        None
    }

    /// Icons any row of its panel can show, made before a row first does.
    fn row_icons(_: &Self::State) -> Vec<PathBuf> {
        Vec::new()
    }

    /// Takes the bar's place while [`Local::popup`] says so; the pointer leaving does not close it.
    fn popup<'a>(&self, _: &Self::State, _: &PanelCx<'a>) -> Option<PanelView> {
        None
    }

    /// That pop-up as pieces of glass standing on their own, all of it one unless it says otherwise.
    /// One taking the middle of the screen stays a panel.
    fn pieces<'a>(&self, state: &Self::State, p: &PanelCx<'a>) -> Vec<Piece> {
        self.popup(state, p)
            .map(|view| Piece::new(Self::NAME, view.blocks))
            .into_iter()
            .collect()
    }

    /// Called when [`Local::due`] comes.
    fn elapse(&self, _local: &mut Self::Local, _hovered: bool) {}

    /// The pointer came over this island or left it, as [`Local::pointer`] hears, for a feature
    /// whose shared state cares.
    fn pointer(&self, _local: &mut Self::Local, _over: bool) {}

    /// What it shows in a panel changes as the pointer comes over the island or leaves it, so an
    /// open panel showing it is laid out again then.
    const POINTER: bool = false;

    /// A mark it lends to another feature's rows, asked for by its name, such as what leads a
    /// notification it sent, showing the `mood` that notification was sent with.
    fn lead(&self, _local: &Self::Local, _mood: Option<&str>) -> Option<Mark> {
        None
    }

    fn osd(_before: &Self::State, _after: &Self::State) -> Option<Osd> {
        None
    }

    /// Views its panel can be opened on, such as its tabs: `island ctl open PANEL VIEW`.
    const VIEWS: &'static [&'static str] = &[];

    /// Its views are named in its settings, such as menus, so `island ctl` takes any word for one
    /// and the panel says when it has no view of that name.
    const NAMED_VIEWS: bool = false;

    const KEYBOARD: bool = false;

    fn key(&self, _: &Self::State, _local: &mut Self::Local, _key: &Key) -> Outcome {
        Outcome::Close
    }

    /// A modifier came up while its panel takes the keyboard, such as Alt for a switcher opened
    /// with Alt held; ignored unless a panel acts on it.
    fn released(&self, _: &Self::State, _local: &mut Self::Local, _: Modifier) -> Outcome {
        Outcome::Open
    }
}

/// A feature's part of the dashboard's overview.
#[derive(Default)]
pub struct Dashboard {
    /// Action tiles with their states, among every feature's under what needs a look.
    pub switches: Vec<ActionTile>,
    /// Each a [`Block::Card`], in the overview's balanced columns.
    pub cards: Vec<Block>,
    /// What needs a look now, at the overview's top.
    pub warnings: Vec<Warning>,
}

impl Dashboard {
    pub fn is_empty(&self) -> bool {
        self.switches.is_empty() && self.cards.is_empty() && self.warnings.is_empty()
    }
}

pub struct IslandInfo<'a> {
    pub monitor: Option<&'a Monitor>,
    /// Every monitor and window the compositor reports.
    pub snapshot: Option<&'a Snapshot>,
    pub panel_open: bool,
}

pub trait Local: 'static {
    fn advance(&mut self, _dt: f32, _now: Instant) {}

    /// While not settled, the island keeps drawing frames.
    fn is_settled(&self) -> bool {
        true
    }

    /// Unsettled, but only by slow motion, which the island draws at `marquee::TICK` rather than
    /// every frame the display has.
    fn is_drifting(&self) -> bool {
        false
    }

    /// Unsettled only by its own quick motion, which the island draws at `marquee::BRISK`.
    fn is_brisk(&self) -> bool {
        false
    }

    fn panel_closed(&mut self) {}

    /// Its panel opened from something else showing, before any view it is opened on is shown.
    fn panel_opened(&mut self) {}

    fn popup(&self) -> bool {
        false
    }

    /// Holds its panel to this width and height for the view it shows now, in place of
    /// [`Surface::PANEL_SIZE`], such as a small first view opening onto larger ones.
    fn panel_size(&self) -> Option<(f32, f32)> {
        None
    }

    /// Where it has the island stand: in the bar, or off it, such as in the middle of the screen
    /// with its pop-up while the session ends.
    fn stance(&self) -> Stance {
        Stance::Bar
    }

    /// While its panel shows, whether it wants the keys; a feature that takes the keyboard can let
    /// go of it on a view with nothing to type into.
    fn keyboard(&self) -> bool {
        true
    }

    /// A click off a panel that stays open, which lets go of the keyboard as a window losing focus
    /// would, such as by leaving the field it was typing into.
    fn let_go(&mut self) {}

    /// Turns its panel to `view`, one of the feature's `VIEWS`, as it is opened on it.
    fn show(&mut self, _view: &str) {}

    fn popup_shown(&mut self, _shown: bool) {}

    fn pointer(&mut self, _over: bool) {}

    fn due(&self) -> Option<Instant> {
        None
    }

    fn osd(&mut self, _osd: Osd) {}

    /// Measures the text it lays out by, before drawing; true when that changed its layout.
    fn measure(&mut self, _measure: &Measure<'_>) -> bool {
        false
    }
}

pub trait AnyLocal: Local {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

impl<T: Local> AnyLocal for T {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

pub(super) fn widgets_of<F: Surface>() -> impl Iterator<Item = &'static str> {
    F::WIDGETS
        .iter()
        .copied()
        .chain(F::WIDGETS.is_empty().then_some(F::NAME))
}

impl Local for () {}
