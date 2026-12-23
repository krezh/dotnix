//! One island drawn with wgpu: a [`Stage`], its layer surface, and its bar.

#![forbid(unsafe_code)]

use std::{
    any::Any,
    cell::Cell,
    collections::{HashMap, HashSet},
    path::Path,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll},
    time::{Duration, Instant},
};

use futures::{Future, channel::oneshot};
use smithay_client_toolkit::{
    compositor::{CompositorState, Region},
    shell::{
        WaylandSurface,
        wlr_layer::{Layer, LayerSurface},
    },
};
use tracing::debug;
use uuid::Uuid;
use wayland_client::{Connection, Proxy, QueueHandle};
use wayland_protocols::{
    ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
    wp::idle_inhibit::zv1::client::{
        zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1,
        zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1,
    },
    wp::{
        fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1,
        viewporter::client::wp_viewport::WpViewport,
    },
};

use super::{
    app::EffectState,
    beat::Beat,
    blocks::{Blocks, chip_label, chip_look},
    bubble::Bubble,
    carry::{Carry, Home, Mark},
    chrome::{self, Action, Chrome},
    damage::Damage,
    fold,
    glass::Glass,
    laps::Laps,
    menu::{self, Menu},
    node::div,
    node::{Layouts, Painting},
    paint::{Framing, Painter},
    panel::{self, BODY, Built, DROP, Easing, MorphText, Shown},
    records,
    renderer::{
        Chain, Gpu, MERGED_FILL, MERGED_OUTLINE, MERGED_RIM, NO_CHAIN, Presented, Sprite, View,
        Window, chain_of, inside,
    },
    rim,
    stand::Stand,
    tooltip,
    turn::Turn,
    widget::{Drawn, Hit, Layout, Tint, sets, tinted},
};
use crate::{
    bar::{self, DROPDOWN_CHECK, DROPDOWN_CHEVRON, TabStrip, WIDGET_H},
    bar_widget::{Pointer, Press},
    components::measure::Measure,
    components::{
        aura::{Aura, Part as AuraPart},
        badge::{PULSE, pulsed},
        card,
        chart::{self, Phase},
        overscroll::{LET_GO, REACH, settle},
        slider::{HANDLE_W, HELD_H, HOVER_H, STRETCH_REACH},
    },
    components::{
        marquee::{BRISK, TICK},
        slider::{HIT_H, OnChange},
    },
    compositor,
    config::{Bar, Look, Widget},
    control::Switch,
    features::{self, AnyLocal, Outcome, WidgetCx},
    glyphs::Glyphs,
    key::{Key, Modifier},
    math::{color, smoothstep},
    menu::MenuNode,
    merge::{MAX_DROPS, Merge, Split},
    panel::{Block, Handler, SharedString, Ui},
    panels,
    rim::{Edge, Rim},
    spring::{Spring, rubber, unrubber},
    stage::{
        COLLAPSED_H, COLLAPSED_LAYER, CONTENT_DRIFT, CONTENT_IN, CONTENT_OUT, Grab, Mode,
        PANEL_ROOM, Panel, SHAPE_SPRING, SURFACE_H, SURFACE_W, Shape, Stage, collapsed_width,
        glide,
    },
    theme::{SURFACE, SURFACE_BORDER_ALPHA, SURFACE1, TEXT},
    tooltip::Tooltip,
    ui::{CONTROL_RADIUS, INSET},
    wm::Snapshot,
};

mod portrait;

const MAX_STEP: Duration = Duration::from_millis(50);
/// How far the menu hangs from the bar before the rim has faded out under it.
const RIM_MENU_FADE: f32 = 12.0;
const TIP_DELAY: Duration = Duration::from_millis(500);
const MENU_GAP: f32 = 6.0;
const LEAVE_GRACE: Duration = Duration::from_millis(500);
pub const PIXELS_PER_NOTCH: f32 = 50.0;
const LINES_PER_NOTCH: f32 = 3.0;
/// How far a notch of the wheel scrolls a panel.
const WHEEL_PIXELS: f32 = 69.0;
const ROW_PIXELS: f32 = 48.0;
const SHADOW_SIDE: f32 = 45.0;
const POPOVER_MARGIN: f32 = 8.0;
const HELD_DIM: f32 = 0.85;
const FILL_EPSILON: f32 = 0.001;
const FOLLOW_SLACK: f32 = 24.0;
const DEFAULT_FRAME_TIME: Duration = Duration::from_micros(16_667);
const SLOW_FRAME: Duration = Duration::from_millis(3);
const GAP: Duration = Duration::from_millis(12);
const SHADOW_BELOW: f32 = 55.0;
/// How faded a hiding island is before the compositor stops blurring behind it.
const BLUR_GONE: f32 = 0.35;
/// The longest the droplets over a fullscreen window take the pointer for one ask, in case the
/// key that asked is let go unseen.
const REACH_MOST: Duration = Duration::from_secs(10);
/// How long after starting, and between panels, the island waits idle before laying out a panel
/// never yet opened.
const WARM_AFTER: Duration = Duration::from_secs(3);
const WARM_GAP: Duration = Duration::from_millis(50);
/// Mouse buttons as Linux numbers them.
const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;
const MIDDLE: u32 = 0x112;

/// What pressing `button` on a widget's `hit` does.
fn bar_press(hit: &Hit, button: u32) -> Option<Press> {
    match button {
        LEFT => hit.on_click.clone(),
        RIGHT => hit.on_right.clone(),
        MIDDLE => hit.on_middle.clone(),
        _ => None,
    }
}

struct Cached {
    drawn: Drawn,
    /// Drawn afresh at this time, or `None` until something changes.
    redraw_at: Option<Instant>,
    /// Animating, so it can be redrawn early with any frame drawn anyway.
    moving: bool,
}

/// How the pointer looks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cursor {
    Default,
    Pointer,
    Text,
    Grab,
    Grabbing,
}

struct Over {
    /// How far past an end it is pulled, above 0 past the top.
    pull: f32,
    last: Option<Instant>,
    stretch: Spring,
}

enum Act {
    Chrome(Action),
    Panel(Handler),
    Bar(Press, f32),
    Menu(menu::Action),
}

/// Taken as a button went down; acts if the button comes up still on `rect`.
struct Pressed {
    act: Act,
    rect: [f32; 4],
    /// `rect` is in the panel's own coordinates.
    panel: bool,
    sprites: (usize, usize),
}

struct Growing {
    grown: Spring,
    revealed: Spring,
    open: bool,
    /// Where what opens it is, followed smoothly, as it can change size when picked from.
    left: Spring,
    width: Spring,
}

impl Growing {
    fn new() -> Self {
        Self {
            grown: Spring::new(0.0, SHAPE_SPRING, 0.001),
            revealed: Spring::new(0.0, CONTENT_IN, 0.002),
            open: false,
            left: Spring::new(0.0, SHAPE_SPRING, 0.1),
            width: Spring::new(0.0, SHAPE_SPRING, 0.1),
        }
    }

    /// Whether its rows have grown far enough to answer the pointer.
    fn is_live(&self) -> bool {
        self.open && self.grown.value().clamp(0.0, 1.0) >= crate::components::popover::ROWS_AT
    }

    fn is_settled(&self) -> bool {
        self.grown.is_settled()
            && self.revealed.is_settled()
            && self.left.is_settled()
            && self.width.is_settled()
    }
}

/// A slider held by the pointer.
#[derive(Clone)]
struct Grip {
    key: u64,
    rect: [f32; 4],
    on_change: OnChange,
    /// Where on its end it was taken.
    offset: f32,
}

struct Awaited {
    source: String,
    response: oneshot::Receiver<Option<MenuNode>>,
    anchor: f32,
    pick: Box<dyn Fn(i32)>,
    /// The bar hit that asked for it.
    home: Option<(Widget, usize)>,
}

struct Tip {
    text: Tooltip,
    since: Instant,
    at: (f32, f32),
    /// Reads off a chart, so changes as the pointer and the chart move.
    charted: bool,
    /// When what is under the pointer was last looked at again, for content changing beneath it.
    rechecked: Instant,
}

/// How often what is under a still pointer is looked at again, rather than at every frame.
const RETIP_EVERY: Duration = Duration::from_millis(100);

/// Names what a hover in a panel covers by where it was laid out.
fn pane_key(rect: [f32; 4]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    rect.map(|edge| edge.round() as i32).hash(&mut hasher);
    hasher.finish()
}

/// What a hover on the bar covers:a set of widgets side by side, by its place, or one of a
/// widget's hits.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum BarPane {
    Set(usize),
    Hit(Widget, usize),
}

/// A drop of glass below a widget, as placed: its middle, radius and how softly it blends, then
/// what it carries.
struct Dripped {
    shape: [f32; 4],
    picture: Option<crate::picture::Picture>,
    side: f32,
    opacity: f32,
}

/// A hit placed in the frame just composed.
struct Placed {
    widget: Widget,
    index: usize,
    x: f32,
    y: f32,
    w: f32,
}

pub struct Island {
    window: Window,
    damage: Damage,
    pub stage: Stage,
    pub output: wayland_client::protocol::wl_output::WlOutput,
    /// The last frame's sprites, kept so each frame reuses the allocation.
    frame: Vec<Sprite>,
    pub blur: Option<ExtBackgroundEffectSurfaceV1>,
    pub scale: f32,
    /// Keeps the compositor's fractional scale coming, while there is one.
    pub fractional: Option<(WpViewport, WpFractionalScaleV1)>,
    pub configured: bool,
    pub turn: Turn,
    pub dirty: bool,
    /// How tall its screen is, which no panel outgrows.
    screen_h: f32,
    /// Where it stands on its screen, and how big its surface is.
    pub stand: Stand,
    look: Look,
    cache: HashMap<Widget, Cached>,
    /// Each widget that asked for a droplet, as last drawn there, and whether it still does; once
    /// it stops it stays drawn while its droplet melts back in.
    carried: HashMap<Widget, (Drawn, bool)>,
    /// The droplets splitting off the bar, as the shader takes them.
    chain: Chain,
    /// The same droplets, for the regions the compositor takes.
    splits: Vec<Split>,
    /// The drop of glass below a widget drawn this frame, as the shader takes it.
    drip_shape: [f32; 4],
    last_frame: Option<Instant>,
    started: Instant,
    /// Panels still to be laid out unseen, so their first opening has its text and icons made;
    /// `None` until listed.
    warm: Option<Vec<Panel>>,
    warmed_at: Option<Instant>,
    pointer: Option<(f32, f32)>,
    pointed: bool,
    tip: Option<Tip>,
    placed: Vec<Placed>,
    body: [f32; 4],
    /// Where the last frame's sprites stop being glass and start being what is on it.
    content: usize,
    /// Each widget in the bar this frame, and where.
    row: Vec<(Widget, [f32; 4])>,
    region: Option<Vec<[i32; 4]>>,
    /// Sitting beneath fullscreen windows, on the top layer, while nothing of it shows.
    sunk: bool,
    inhibitor: Option<ZwpIdleInhibitorV1>,
    pace: Option<Duration>,
    drew_at: Instant,
    /// When the frame being drawn will be shown, so what loops is placed for that moment.
    shown_at: Instant,
    /// When features still moving were last drawn anew.
    moved_at: Instant,
    strip: TabStrip,
    /// Each panel on show, as it was last laid out.
    built: HashMap<usize, Built>,
    /// Each layer's panel as last measured and laid out, so doing it again works out only what
    /// changed.
    layouts: HashMap<usize, (Layouts, Layouts)>,
    /// Where everything easing in each built panel has got to.
    eases: HashMap<usize, HashMap<u64, Spring>>,
    /// The hover in each built panel, by where what it covers was laid out.
    panel_glass: HashMap<usize, Glass<u64>>,
    /// The hover on the bar's widgets.
    bar_glass: Glass<BarPane>,
    /// The hover on a panel's tabs and close button.
    chrome_glass: Glass<chrome::Pane>,
    /// Each busy widget's beam.
    bar_beams: HashMap<Widget, panel::Beam>,
    /// Each busy thing's beam in a panel.
    panel_beams: HashMap<u64, panel::Beam>,
    /// A beam showed in the last frame.
    beaming: bool,
    aura: Aura,
    aura_room: Option<usize>,
    /// What to draw of the glow as last made, when, and over how wide and how tall an area: the
    /// bar, down to the bottom of the menu hanging from it.
    aura_shown: Option<([f32; 4], Instant, [f32; 2])>,
    /// The menu hanging from the bar as last drawn, blended into it.
    merge: Option<Merge>,
    /// How far each dropdown or menu has grown from what opens it.
    growing: HashMap<SharedString, Growing>,
    /// What was chosen on each dropdown when it last stood open.
    chosen: HashMap<SharedString, Option<usize>>,
    /// Rows scrolled that have not added up to a whole one.
    rows_scrolled: f32,
    /// A handler asked that nothing under it hears of the press.
    stopped: bool,
    /// How far each thing that scrolls is pulled past an end.
    overs: HashMap<SharedString, Over>,
    /// Since when each name the pointer is on has been gliding.
    glides: HashMap<u64, Instant>,
    /// What a button going down took, to act on when it comes up.
    pressed: Option<Pressed>,
    /// How tall each slider's handle is.
    grips: HashMap<u64, Spring>,
    /// How far the slider `pulled` is pulled past an end.
    stretch: Spring,
    pulled: Option<u64>,
    /// How far each thing coming into view or going has got.
    rises: HashMap<usize, HashMap<u64, Spring>>,
    /// What each bar widget's text shows.
    widget_texts: HashMap<Widget, HashMap<u64, Shown>>,
    /// What each built panel's text shows.
    texts: HashMap<usize, HashMap<u64, Shown>>,
    /// Lay the panel out again before drawing it.
    stale: bool,
    /// Features that changed while a panel was open, laying it out again only if it shows them.
    changed: HashSet<&'static str>,
    offsets: HashMap<SharedString, f32>,
    /// Where each panel was scrolled to when it last closed, so it opens there again.
    scrolled: HashMap<Panel, HashMap<SharedString, f32>>,
    chrome: Vec<chrome::Hit>,
    panel_at: (f32, f32),
    /// Held while a panel is open, so what it shows keeps being read.
    panel_watch: Option<Box<dyn Any>>,
    /// Until when the droplets kept over a fullscreen window take the pointer, as while a key is
    /// held.
    reach_until: Option<Instant>,
    /// Lay the open panel out again this often, for what moves without new state.
    refresh: Option<Duration>,
    refreshed: Instant,
    /// The slider the pointer holds.
    held: Option<Grip>,
    /// The row last told the pointer came onto it.
    entered: Option<[f32; 4]>,
    /// The rows scrolled under the pointer, so the one under it is told again once they are laid
    /// out.
    reenter: bool,
    leave_at: Option<Instant>,
    /// The parts that moved last frame, which show where they came to rest once more.
    moving: Vec<&'static str>,
    /// When each countdown last changed.
    countdowns: HashMap<SharedString, Instant>,
    redraw: Cell<Option<Duration>>,
    redraw_at: Option<Instant>,
    menu: Option<Menu>,
    /// A menu on its way from the app.
    awaited: Option<Awaited>,
    /// Since the island started moving, and when it did.
    frames: Option<(u32, Instant)>,
    bubble: Bubble,
    /// Pictures carried between the bar, a peek at what is folded and the menu's row of icons.
    carry: Carry,
    /// The widget a menu of icons hangs from, and the hit in it the menu follows; the pointer
    /// leaving both closes it, at this time.
    menu_home: Option<(Widget, usize)>,
    menu_leave_at: Option<Instant>,
    /// The menu of one of the icons in the row, on its way from the app, by the icon's key.
    awaited_icon: Option<(String, oneshot::Receiver<Option<MenuNode>>)>,
    /// The bar hit a button last went down on, which a menu it opens hangs from.
    pressing: Option<(Widget, usize)>,
    /// The drop of glass below a widget as last placed, drawn with the glass of the next frame.
    drip: Option<Dripped>,
    /// How long its monitor shows each frame.
    frame_time: Duration,
    /// When the compositor last showed one of its frames.
    pub beat: Beat,
}

/// The most a panel can take on a screen `screen_h` tall, `top` above the island.
fn panel_room(view: &crate::panel::PanelView, screen_h: f32, top: f32) -> (f32, f32) {
    (
        view.room()
            .unwrap_or(0.0)
            .max(PANEL_ROOM - 2.0 * SHADOW_SIDE)
            .min(SURFACE_W - 2.0 * SHADOW_SIDE),
        screen_h.min(SURFACE_H) - top - SHADOW_BELOW,
    )
}

impl Island {
    pub fn new(
        stage: Stage,
        layer: LayerSurface,
        output: wayland_client::protocol::wl_output::WlOutput,
        scale: f32,
        look: Look,
    ) -> Self {
        Self {
            stage,
            window: Window::new(layer),
            output,
            frame: Vec::with_capacity(2048),
            damage: Damage::default(),
            blur: None,
            scale,
            fractional: None,
            configured: false,
            turn: Turn::new(),
            dirty: true,
            screen_h: SURFACE_H,
            stand: Stand::new(),
            look,
            cache: HashMap::new(),
            carried: HashMap::new(),
            chain: NO_CHAIN,
            splits: Vec::new(),
            drip_shape: [0.0; 4],
            last_frame: None,
            started: Instant::now(),
            warm: None,
            warmed_at: None,
            pointer: None,
            pointed: false,
            tip: None,
            placed: Vec::new(),
            body: [0.0; 4],
            region: None,
            sunk: false,
            inhibitor: None,
            pace: None,
            drew_at: Instant::now(),
            shown_at: Instant::now(),
            moved_at: Instant::now(),
            strip: TabStrip::default(),
            built: HashMap::new(),
            layouts: HashMap::new(),
            eases: HashMap::new(),
            panel_glass: HashMap::new(),
            bar_glass: Glass::default(),
            chrome_glass: Glass::default(),
            bar_beams: HashMap::new(),
            panel_beams: HashMap::new(),
            beaming: false,
            aura: Aura::default(),
            aura_room: None,
            content: 0,
            row: Vec::new(),
            aura_shown: None,
            merge: None,
            growing: HashMap::new(),
            chosen: HashMap::new(),
            rows_scrolled: 0.0,
            stopped: false,
            overs: HashMap::new(),
            glides: HashMap::new(),
            pressed: None,
            grips: HashMap::new(),
            stretch: Spring::new(0.0, SHAPE_SPRING, 0.1),
            pulled: None,
            rises: HashMap::new(),
            widget_texts: HashMap::new(),
            texts: HashMap::new(),
            stale: false,
            changed: HashSet::new(),
            offsets: HashMap::new(),
            scrolled: HashMap::new(),
            chrome: Vec::new(),
            panel_at: (0.0, 0.0),
            panel_watch: None,
            reach_until: None,
            refresh: None,
            refreshed: Instant::now(),
            held: None,
            entered: None,
            reenter: false,
            leave_at: None,
            moving: Vec::new(),
            countdowns: HashMap::new(),
            redraw: Cell::new(None),
            redraw_at: None,
            menu: None,
            awaited: None,
            frames: None,
            bubble: Bubble::new(),
            carry: Carry::default(),
            menu_home: None,
            menu_leave_at: None,
            awaited_icon: None,
            pressing: None,
            drip: None,
            frame_time: DEFAULT_FRAME_TIME,
            beat: Beat::default(),
        }
    }

    /// Its monitor's refresh rate in millihertz, as the compositor gives it; 0 if it has none.
    pub fn set_refresh_rate(&mut self, millihertz: i32) {
        self.frame_time = u64::try_from(millihertz)
            .ok()
            .filter(|rate| *rate > 0)
            .map_or(DEFAULT_FRAME_TIME, |rate| {
                Duration::from_nanos(1_000_000_000_000 / rate)
            });
    }

    pub fn layer(&self) -> &LayerSurface {
        self.window.native()
    }

    pub fn has_surface(&self) -> bool {
        self.window.drawing().is_some()
    }

    pub fn clear_surface(&mut self) {
        self.window.clear_window();
    }

    pub fn bind_surface(&mut self, gpu: &Gpu) -> Result<(), String> {
        let (width, height) = self.buffer_size();
        let surface = self.window.bind(gpu)?;
        gpu.configure(surface, width, height);
        self.dirty = true;
        Ok(())
    }

    pub fn start_gpu(&mut self, conn: &Connection, size: [f32; 2]) -> Result<Gpu, String> {
        let (width, height) = self.buffer_size();
        let (gpu, surface) = self.window.start_gpu(conn, size)?;
        gpu.configure(surface, width, height);
        self.dirty = true;
        Ok(gpu)
    }

    /// `pace` as a whole number of the monitor's frames, so frames drawn at it keep the same place
    /// between the monitor's refreshes instead of drifting across them.
    fn on_beat(&self, pace: Duration) -> Duration {
        let frames = (pace.as_secs_f64() / self.frame_time.as_secs_f64())
            .round()
            .max(1.0);
        self.frame_time.mul_f64(frames)
    }

    pub fn set_output_name(&mut self, name: &str) {
        self.stage.display = Some(Uuid::new_v5(&Uuid::NAMESPACE_DNS, name.as_bytes()));
        self.stage.monitor_stale = true;
    }

    fn forget_widgets_of(&mut self, name: &str) {
        let Some(feature) = self.stage.features.get(name) else {
            return;
        };
        for widget in feature.widgets() {
            self.cache.remove(&Widget(widget));
        }
    }

    /// Draws at `scale` from now on.
    pub fn set_scale(&mut self, scale: f32, gpu: Option<&Gpu>) {
        if (scale - self.scale).abs() < f32::EPSILON {
            return;
        }
        self.scale = scale;
        if let (Some(surface), Some(gpu)) = (self.window.drawing(), gpu) {
            let (w, h) = self.buffer_size();
            gpu.configure(surface, w, h);
        }
        self.stale = true;
        self.forget_widgets();
    }

    pub fn buffer_size(&self) -> (u32, u32) {
        let (width, height) = self.stand.size;
        (
            (width * self.scale).round() as u32,
            (height * self.scale).round() as u32,
        )
    }

    pub fn set_screen_height(&mut self, height: f32) {
        if self.screen_h != height {
            self.screen_h = height;
            self.stale = true;
            self.dirty = true;
        }
    }

    /// The compositor gave its surface `size`, its own room or the whole screen.
    pub fn resized(&mut self, (width, height): (u32, u32), gpu: Option<&Gpu>) {
        let size = (width as f32, height as f32);
        if width == 0 || height == 0 || size == self.stand.size {
            return;
        }
        self.stand.size = size;
        if let Some((viewport, _)) = &self.fractional {
            viewport.set_destination(width as i32, height as i32);
        }
        if let (Some(surface), Some(gpu)) = (self.window.drawing(), gpu) {
            let (w, h) = self.buffer_size();
            gpu.configure(surface, w, h);
        }
        self.region = None;
        self.last_frame.get_or_insert_with(Instant::now);
        self.dirty = true;
    }

    /// The atlas was emptied: whatever was laid out from it has to be made again.
    pub fn forget_atlas(&mut self) {
        let active = self.stage.active_layer();
        self.built.retain(|layer, _| Some(*layer) == active);
        self.aura_room = None;
        self.aura_shown = None;
        self.forget_widgets();
        self.stale = true;
        self.dirty = true;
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
        if self.stage.fullscreen || !self.stage.shows_local(name) {
            return;
        }
        tracing::trace!(target: "island::frames", feature = name, "panel moved");
        self.note_change(name);
        self.dirty = true;
    }

    fn note_change(&mut self, name: &'static str) {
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
    fn sync_popups(&mut self) {
        let waiting = self.stage.popup_waiting();
        let centered = self.stage.stance().centered();
        if centered {
            self.close_menu();
        }
        match self.stage.mode {
            Mode::Collapsed if waiting && self.menu.is_none() => {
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

    fn sync_monitor(&mut self) {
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

    #[tracing::instrument(level = "trace", skip_all)]
    fn draw_widget(
        &mut self,
        kind: Widget,
        glyphs: &Glyphs,
        painter: &mut Painter,
        gpu: &Gpu,
        now: Instant,
    ) {
        let Widget(name) = kind;
        tracing::trace!(target: "island::frames", widget = name, "draw widget");
        let Some(feature) = self.stage.features.owning(name) else {
            return;
        };
        let state = self
            .stage
            .held
            .iter()
            .find(|slot| slot.key == name)
            .map_or_else(|| feature.snapshot(), |slot| slot.item.clone());
        let local = self
            .stage
            .locals
            .iter()
            .find(|(owner, _)| *owner == feature.name())
            .map(|(_, local)| &**local);
        let spacing = self.stage.layout.spacing;
        let grouped = self.stage.layout.group.contains(&kind);
        let half = bar::half(spacing);
        let mut w = WidgetCx::new(half, grouped, glyphs, local);
        let mut widget = feature.widget(name, &*state, &mut w);
        let asks = widget.as_ref().is_some_and(|widget| widget.droplet);
        // Over a fullscreen window the island stands as the droplets kept there, so they are drawn
        // as the bar's own widgets.
        let perched = asks
            && self.stage.fullscreen
            && !self.stage.clearing
            && self.stage.layout.over_fullscreen.contains(&kind);
        let moved = if perched {
            self.stage.perched.insert(name)
        } else {
            self.stage.perches.forget(name);
            self.stage.perched.remove(name)
        };
        // The first of them in the layout stands as the island; the rest split off it as droplets
        // of their own, so a change in which they are can change each one's part.
        let lead = self
            .stage
            .layout
            .widgets()
            .find(|Widget(widget)| self.stage.perched.contains(widget));
        let droplet = asks && lead != Some(kind);
        if moved {
            let others: Vec<Widget> = self
                .stage
                .layout
                .widgets()
                .filter(|other| *other != kind && self.stage.perched.contains(other.0))
                .collect();
            for other in others {
                self.cache.remove(&other);
            }
        }
        // There, it shows whole only for a while after it comes or changes, resting as its glyph.
        let mut opens = None;
        let mut closing_text = false;
        if perched && let Some(shown) = widget.as_mut() {
            let (open, next) = self.stage.perches.look(name, fold::said(shown), now);
            opens = next;
            if !open {
                if shown.rest.is_empty() && self.stage.perches.reveal(name) > 0.005 {
                    closing_text = true;
                } else {
                    fold::to_glyph(shown);
                }
            }
        }
        if moved {
            tracing::debug!(target: "island::frames", widget = name, perched, "perched changed");
        }
        let nothing = HashMap::new();
        let mut layout = Layout {
            painter,
            gpu,
            scale: self.scale,
            hover_inset: if droplet { 0.0 } else { spacing / 2.0 },
            half,
            grouped: grouped && !droplet,
            started: self.started,
            before: self.widget_texts.get(&kind).unwrap_or(&nothing),
            owner: format!("{}-{}", kind.0, self.output.id().protocol_id()),
        };
        let hover_inset = layout.hover_inset;
        let mut drawn = widget
            .map(|widget| layout.draw(&widget))
            .unwrap_or_default();
        if closing_text && let Some((_, lead_right)) = drawn.lead {
            let folded = lead_right + half;
            drawn.width = folded;
            if let Some((_, rect)) = &mut drawn.busy {
                rect[2] = (folded - 2.0 * hover_inset).max(0.0);
            }
        }
        self.widget_texts
            .insert(kind, std::mem::take(&mut drawn.texts));
        let redraw_at = w.next_redraw().map(|after| now + after);
        let redraw_at = match (redraw_at, opens) {
            (Some(at), Some(opens)) => Some(at.min(opens)),
            (at, opens) => at.or(opens),
        };
        let tick = now + self.on_beat(TICK);
        let moving = drawn.moving;
        let redraw_at = if moving {
            Some(redraw_at.map_or(tick, |at| at.min(tick)))
        } else {
            redraw_at
        };
        let changed = if droplet {
            self.carried.insert(kind, (drawn, true));
            self.cache.insert(
                kind,
                Cached {
                    drawn: Drawn::default(),
                    redraw_at,
                    moving,
                },
            );
            self.stage.droplets.insert(name)
        } else {
            if let Some((_, live)) = self.carried.get_mut(&kind) {
                *live = false;
            }
            self.cache.insert(
                kind,
                Cached {
                    drawn,
                    redraw_at,
                    moving,
                },
            );
            self.stage.droplets.remove(name)
        };
        if changed || moved {
            self.stage.sync_held();
        }
    }

    /// Draws the widgets the bar has no picture of yet.
    fn draw_missing(&mut self, glyphs: &Glyphs, painter: &mut Painter, gpu: &Gpu, now: Instant) {
        let wanted: Vec<Widget> = self
            .stage
            .layout
            .widgets()
            .filter(|kind| !self.cache.contains_key(kind))
            .collect();
        for kind in wanted {
            self.draw_widget(kind, glyphs, painter, gpu, now);
        }
    }

    /// What the bar holds and how wide each widget is at its fold.
    fn shown(&self, target: bool) -> impl Iterator<Item = (Widget, f32, f32, f32)> + '_ {
        let spacing = self.stage.layout.spacing;
        self.stage.layout.widgets.iter().filter_map(move |kind| {
            let Widget(name) = *kind;
            let kept = !self.stage.fullscreen || self.stage.perched.contains(name);
            if self.stage.droplets.contains(name) || !kept {
                return None;
            }
            let rest = self
                .stage
                .features
                .owning(name)
                .map_or(0.0, |feature| feature.rest_width(name, spacing));
            let presence = match self.stage.held.iter().find(|slot| slot.key == name) {
                Some(slot) if target => slot.presence.target(),
                Some(slot) => slot.presence.value().clamp(0.0, 1.0),
                None if rest > 0.0 => 0.0,
                None => return None,
            };
            let natural = self
                .cache
                .get(kind)
                .map_or(0.0, |cached| cached.drawn.width);
            let width = rest + (natural - rest).max(0.0) * presence;
            Some((*kind, width, presence, rest))
        })
    }

    fn bar_width(&self, target: bool) -> f32 {
        let widgets = self
            .shown(target)
            .map(|(_, width, _, _)| width)
            .sum::<f32>();
        2.0 * bar::edge(&self.stage.layout) + widgets
    }

    /// What the feature the layout gives the rim shows along the island's edges.
    fn rims(&self) -> Vec<Rim> {
        let shown = || {
            let Widget(name) = self.stage.layout.rim?;
            let local = self.stage.local(name)?;
            Some(self.stage.features.get(name)?.rims(local))
        };
        shown().unwrap_or_default()
    }

    #[tracing::instrument(level = "trace", skip_all)]
    fn retarget(&mut self) {
        let shape = self.stage.desired_shape(Some(self.bar_width(true)));
        if self.stage.morph.fit(shape) {
            self.dirty = true;
        }
        let active = self.stage.active_layer();
        self.stage.morph.fade(active);
        match self.stage.mode {
            Mode::Open(kind) if bar::tab_index(kind).is_some() => {
                let at_once = self.stage.morph.chrome.value() < 0.05;
                self.strip.pick(kind, at_once);
                self.stage.morph.show_chrome();
            }
            _ => self.stage.morph.hide_chrome(),
        }
    }

    pub fn set_mode(&mut self, mode: Mode) {
        let mode = self.stage.resolved(mode);
        if self.stage.mode == mode {
            return;
        }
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
        if mode == Mode::Open(Panel::Dashboard) {
            let watches: Vec<Box<dyn Any>> = features::dashboard_tabs()
                .into_iter()
                .filter_map(|(name, _, _)| self.stage.features.get(name)?.panel_opened())
                .chain(
                    self.stage
                        .features
                        .iter()
                        .filter_map(|feature| feature.dashboard_opened()),
                )
                .collect();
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

    /// When the island, idle and closed, next lays out a panel never yet opened.
    fn warm_at(&self) -> Option<Instant> {
        let idle = self.stage.mode == Mode::Collapsed && !self.dirty && self.last_frame.is_none();
        let pending = self.warm.as_ref().is_none_or(|warm| !warm.is_empty());
        (idle && pending).then(|| {
            let after = self
                .warmed_at
                .map_or(self.started + WARM_AFTER, |at| at + WARM_GAP);
            after.max(self.drew_at + WARM_GAP)
        })
    }

    /// Lays out one panel never yet opened, unseen, so the text, glyphs and icons it needs are
    /// made before it first opens rather than on its first frame. Whether one was.
    #[tracing::instrument(level = "trace", skip_all)]
    pub fn warm_next(&mut self, glyphs: &Glyphs, painter: &mut Painter, gpu: &Gpu) -> bool {
        if self.warm_at().is_none_or(|at| at > Instant::now()) {
            return false;
        }
        let features = &self.stage.features;
        let warm = self.warm.get_or_insert_with(|| {
            features
                .iter()
                .map(|feature| Panel::Feature(feature.name()))
                .chain([Panel::Dashboard])
                .collect()
        });
        let Some(panel) = warm.pop() else {
            return false;
        };
        self.warmed_at = Some(Instant::now());
        self.lay_out_unseen(panel, glyphs, painter, gpu);
        true
    }

    fn lay_out_unseen(&mut self, panel: Panel, glyphs: &Glyphs, painter: &mut Painter, gpu: &Gpu) {
        let redraw = Cell::new(None);
        let lent = self.stage.lent.borrow().clone();
        let view = match panel {
            Panel::Dashboard => Some(panels::dashboard(self.stage.dashboard(glyphs, &redraw))),
            Panel::Feature(name) => self.stage.feature_panel(name, glyphs, &redraw),
            Panel::Popups => None,
        };
        *self.stage.lent.borrow_mut() = lent;
        let Some(view) = view else {
            return;
        };
        let offsets = HashMap::new();
        let nothing = HashMap::new();
        let mut painting = Painting {
            painter,
            gpu,
            scale: self.scale,
            built: Built::default(),
            offsets: &offsets,
            holder_rect: [0.0; 4],
            lighting: None,
            before: &nothing,
            path: 0,
            align: 0.0,
            paints: 0,
            still: false,
            full: None,
            area: None,
            list: None,
        };
        let max = panel_room(&view, self.screen_h, self.look.top);
        let mut blocks = Blocks {
            painting: &mut painting,
            popovers: Vec::new(),
            prompt: None,
            island_w: self.stage.morph.w.value(),
            sliding: false,
            chosen: HashMap::new(),
            grow: None,
            chevron: glyphs.get(DROPDOWN_CHEVRON).map(Path::to_path_buf),
            check: glyphs.get(DROPDOWN_CHECK).map(Path::to_path_buf),
        };
        let fixed = match panel {
            Panel::Feature(name) => self
                .stage
                .feature_panel_size(name)
                .or_else(|| features::panel_size(name)),
            _ => None,
        };
        let (mut measured, mut kept) = <(Layouts, Layouts)>::default();
        let node = match fixed {
            Some((w, h)) => div()
                .w(w)
                .h(h)
                .child(blocks.panel(view, w, (w, h)).named(BODY)),
            None => {
                let panel = blocks.panel(view, 0.0, max).named(BODY);
                let (width, _) = blocks.painting.measure_kept(&panel, None, &mut measured);
                panel.w(width)
            }
        };
        painting.paint_kept(&node, None, (0.0, 0.0), &mut kept);
    }

    #[tracing::instrument(level = "trace", skip_all)]
    fn refresh_panel(&mut self, glyphs: &Glyphs, painter: &mut Painter, gpu: &Gpu) {
        let Mode::Open(panel) = self.stage.mode else {
            return;
        };
        let changed = std::mem::take(&mut self.changed);
        if !self.stale
            && changed
                .iter()
                .any(|name| self.stage.shows_feature(name, glyphs))
        {
            self.stale = true;
        }
        if !self.stale {
            return;
        }
        self.stale = false;
        self.stage.lent.borrow_mut().clear();
        self.refreshed = self.shown_at;
        self.redraw.set(None);
        let describe = tracing::trace_span!("describe").entered();
        let view = match panel {
            Panel::Dashboard => Some(panels::dashboard(
                self.stage.dashboard(glyphs, &self.redraw),
            )),
            Panel::Feature(name) => self.stage.feature_panel(name, glyphs, &self.redraw),
            Panel::Popups => self.stage.popups(glyphs, &self.redraw),
        };
        drop(describe);
        self.redraw_at = self.redraw.get().map(|after| Instant::now() + after);
        let view = view.unwrap_or_else(panels::empty);
        let key = view.key();
        let frozen = self.stage.morph.frozen[panel.layer()]
            .filter(|(frozen, _)| *frozen == key)
            .map(|(_, shape)| shape);
        let at_end = self.active_built().is_none_or(|built| {
            built.scrolling.iter().all(|area| {
                area.key != BODY
                    || area.reach - self.offsets.get(&area.key).copied().unwrap_or(0.0)
                        < FOLLOW_SLACK
            })
        });
        if at_end && view.blocks.iter().any(Block::follows_end) {
            self.offsets.insert(BODY.into(), f32::MAX);
        }
        let following: Vec<SharedString> = self.active_built().map_or_else(Vec::new, |built| {
            built
                .scrolling
                .iter()
                .filter(|area| {
                    area.follows
                        && area.reach - self.offsets.get(&area.key).copied().unwrap_or(area.reach)
                            < FOLLOW_SLACK
                })
                .map(|area| area.key.clone())
                .collect()
        });
        for key in following {
            self.offsets.insert(key, f32::MAX);
        }
        let (mut measured, mut kept) = self.layouts.remove(&panel.layer()).unwrap_or_default();
        let nothing = HashMap::new();
        let before = self
            .texts
            .get(&panel.layer())
            .filter(|_| self.built.contains_key(&panel.layer()))
            .unwrap_or(&nothing);
        let mut painting = Painting {
            painter,
            gpu,
            scale: self.scale,
            built: Built::default(),
            offsets: &self.offsets,
            holder_rect: [0.0; 4],
            lighting: None,
            before,
            path: 0,
            align: 0.0,
            paints: 0,
            still: false,
            full: None,
            area: None,
            list: None,
        };
        let max = panel_room(&view, self.screen_h, self.look.top);
        let mut blocks = Blocks {
            painting: &mut painting,
            popovers: Vec::new(),
            prompt: None,
            island_w: self.stage.morph.w.value(),
            sliding: false,
            chosen: std::mem::take(&mut self.chosen),
            grow: None,
            chevron: glyphs.get(DROPDOWN_CHEVRON).map(Path::to_path_buf),
            check: glyphs.get(DROPDOWN_CHECK).map(Path::to_path_buf),
        };
        let fixed = match panel {
            Panel::Feature(name) => self
                .stage
                .feature_panel_size(name)
                .or_else(|| features::panel_size(name)),
            _ => None,
        };
        let node = match fixed.map(|(w, h)| Shape { w, h }).or(frozen) {
            Some(shape) => div()
                .w(shape.w)
                .h(shape.h)
                .child(blocks.panel(view, shape.w, (shape.w, shape.h)).named(BODY)),
            None => {
                let panel = blocks.panel(view, 0.0, max).named(BODY);
                let (width, _) = blocks.painting.measure_kept(&panel, None, &mut measured);
                panel.w(width)
            }
        };
        let popovers = blocks.popovers;
        let prompt = blocks.prompt;
        let sliding = blocks.sliding;
        let grow = blocks.grow.take();
        self.chosen = blocks.chosen;
        painting.still = grow.is_some();
        let (width, mut height) = painting.paint_kept(&node, None, (0.0, 0.0), &mut kept);
        if let Some(prompt) = prompt {
            let (_, tall) =
                painting.paint(&records::prompt(prompt, (width, height)), None, (0.0, 0.0));
            height = height.max(tall);
        }
        painting.built.above = Some(painting.built.sprites.len());
        for popover in popovers {
            let Some(anchor) = painting.built.anchors.get(&popover.anchor).copied() else {
                continue;
            };
            let scrolls = painting
                .built
                .scrolled_anchors
                .get(&popover.anchor)
                .map(|(area, _)| *area);
            painting.built.rebuilds(scrolls);
            let hits = painting.built.hits.len();
            if popover.open {
                painting.built.hits.push(panel::Hit {
                    rect: [0.0, 0.0, width, height],
                    on_click: Some(popover.on_toggle),
                    immediate: true,
                    blocks: true,
                    ..panel::Hit::default()
                });
            }
            let list = if popover.drops {
                popover.list
            } else {
                popover.list.min_w(anchor[2])
            };
            let (list_w, list_h) = painting.measure(&list, None);
            let (wanted, top) = if popover.drops {
                (anchor[0] + anchor[2] - list_w, anchor[1] + anchor[3] + DROP)
            } else {
                (anchor[0] + (anchor[2] - list_w) / 2.0, anchor[1])
            };
            let left = wanted
                .clamp(
                    POPOVER_MARGIN,
                    (width - list_w - POPOVER_MARGIN).max(POPOVER_MARGIN),
                )
                .round();
            let from = painting.built.sprites.len();
            let row_hits = painting.built.hits.len();
            painting.paint(&list, None, (left, top.round()));
            let rows = (from, painting.built.sprites.len());
            let rect = [left, top.round(), list_w, list_h];
            let row_hits = if popover.open {
                painting.built.reaches.push(rect);
                (row_hits, painting.built.hits.len())
            } else {
                painting.built.hits.truncate(hits);
                (0, 0)
            };
            let strip = popover.label.as_ref().is_some_and(|(_, strip)| *strip);
            if let Some((words, strip)) = popover.label {
                let opens = glyphs.get(DROPDOWN_CHEVRON).map(Path::to_path_buf);
                let label = chip_label(words, strip, (anchor[2], anchor[3]), opens);
                let hits = painting.built.hits.len();
                painting.paint(&label, None, (anchor[0], anchor[1]));
                painting.built.hits.truncate(hits);
            }
            let (rest, rest_radius, rest_depth) = chip_look(strip);
            let key = popover.anchor;
            painting.built.surfaces.push(panel::Surface {
                key: key.clone(),
                open: popover.open,
                drops: popover.drops,
                anchor,
                rect,
                rest,
                rest_radius,
                rest_depth,
                rows,
                label: (rows.1, painting.built.sprites.len()),
                chip: painting.built.anchored.get(&key).copied(),
                hits: row_hits,
                live: false,
            });
        }
        let mut built = painting.built;
        self.layouts.insert(panel.layer(), (measured, kept));
        built.grow = grow;
        for area in &built.scrolling {
            // The wheel carries on from where its owner scrolled it.
            if area.fixed {
                self.offsets.insert(area.key.clone(), area.painted);
            } else if let Some(offset) = self.offsets.get_mut(&area.key) {
                *offset = offset.min(area.reach);
            }
        }
        built.rescroll(&self.offsets);
        self.stale = sliding;
        // Laid out again on the next frame, so once one view has passed to the next it is laid
        // out without the passing, rather than waiting for something else to draw.
        if sliding {
            self.dirty = true;
        }
        built.width = width.ceil();
        built.height = height.ceil();
        let now = Instant::now();
        for countdown in &built.countdowns {
            self.countdowns.entry(countdown.key.clone()).or_insert(now);
        }
        let shape = Shape {
            w: built.width,
            h: built.height,
        };
        self.stage.morph.frozen[panel.layer()] = Some((key, shape));
        self.texts
            .insert(panel.layer(), std::mem::take(&mut built.texts));
        for surface in &mut built.surfaces {
            let growing = self
                .growing
                .entry(surface.key.clone())
                .or_insert_with(Growing::new);
            let [left, _, width, _] = surface.anchor;
            if growing.open || growing.grown.value().abs() > 0.01 {
                growing.left.retarget(left, SHAPE_SPRING);
                growing.width.retarget(width, SHAPE_SPRING);
            } else {
                growing.left.reset(left);
                growing.width.reset(width);
            }
            if growing.open != surface.open {
                growing.open = surface.open;
                let (to, config) = if surface.open {
                    (1.0, CONTENT_IN)
                } else {
                    (0.0, CONTENT_OUT)
                };
                growing.grown.retarget(to, SHAPE_SPRING);
                growing.revealed.retarget(to, config);
            }
            surface.live = growing.is_live();
        }
        let risen = self.rises.entry(panel.layer()).or_default();
        risen.retain(|key, _| built.rises.iter().any(|rise| rise.key == *key));
        for rise in &built.rises {
            risen.entry(rise.key).or_insert_with(|| {
                let (from, to, config) = if rise.leaving {
                    (1.0, 0.0, CONTENT_OUT)
                } else {
                    (0.0, 1.0, CONTENT_IN)
                };
                if !rise.leaving && panel::stays(&built, rise) {
                    return Spring::new(to, config, FILL_EPSILON);
                }
                let mut spring = Spring::new(from, config, FILL_EPSILON);
                if rise.delay.is_zero() {
                    spring.retarget(to, config);
                } else {
                    spring.retarget_at(to, config, Instant::now() + rise.delay);
                }
                spring
            });
        }
        let shown = self.built.contains_key(&panel.layer());
        let held = self.held.as_ref().map(|grip| grip.rect);
        let springs = self.eases.entry(panel.layer()).or_default();
        springs.retain(|key, _| built.eases.iter().any(|ease| ease.key == *key));
        for ease in &built.eases {
            match springs.get_mut(&ease.key) {
                Some(spring) if shown && (held.is_none() || ease.follows != held) => {
                    match ease.easing {
                        Easing::Edge { right } if ease.value != spring.target() => {
                            let leads = (ease.value > spring.value()) == right;
                            spring.retarget(ease.value, glide(leads));
                        }
                        Easing::Edge { .. } => {}
                        _ => spring.retarget(ease.value, ease.config),
                    }
                }
                Some(spring) => spring.reset(ease.value),
                None => {
                    springs.insert(ease.key, Spring::new(ease.value, ease.config, FILL_EPSILON));
                }
            }
        }
        self.built.insert(panel.layer(), built);
    }

    /// Also shows any pop-up that waited for the menu.
    pub fn close_menu(&mut self) {
        self.awaited = None;
        self.awaited_icon = None;
        self.menu_home = None;
        self.menu_leave_at = None;
        let Some(menu) = self.menu.as_mut().filter(|menu| menu.is_open()) else {
            return;
        };
        menu.close();
        self.last_frame.get_or_insert_with(Instant::now);
        self.dirty = true;
        if self.stage.popup_waiting() {
            self.set_mode(Mode::Collapsed);
        }
    }

    /// Hangs a menu of the icons the widget gave with `source`, at `anchor`.
    fn hang_icons(&mut self, source: String, anchor: f32) {
        let Some((home, icons)) = self.cache.iter().find_map(|(kind, cached)| {
            cached
                .drawn
                .icons
                .as_ref()
                .filter(|(given, _)| *given == source)
                .map(|(_, icons)| (*kind, icons.clone()))
        }) else {
            return;
        };
        if icons.is_empty() || self.stage.mode != Mode::Collapsed || self.stage.fullscreen {
            return;
        }
        let pressed = self.pressing.filter(|(widget, _)| *widget == home);
        let spot = self
            .placed
            .iter()
            .filter(|placed| match pressed {
                Some((_, index)) => placed.widget == home && placed.index == index,
                None => {
                    placed.widget == home && placed.x <= anchor && anchor <= placed.x + placed.w
                }
            })
            .min_by(|a, b| a.w.total_cmp(&b.w))
            .map(|placed| (placed.index, placed.x + placed.w / 2.0));
        let (index, anchor) = spot.unwrap_or((0, anchor));
        self.awaited = None;
        self.awaited_icon = None;
        match &mut self.menu {
            Some(menu) => menu.replace_icons(source, &icons, anchor),
            None => self.menu = Some(Menu::of_icons(source, &icons, anchor)),
        }
        self.menu_home = Some((home, index));
        self.menu_leave_at = None;
        self.last_frame.get_or_insert_with(Instant::now);
        self.dirty = true;
    }

    /// Keeps a menu of icons in step with the icons its widget gives now.
    fn sync_menu_icons(&mut self) {
        let followed = self.menu_home.and_then(|(widget, index)| {
            self.placed
                .iter()
                .find(|placed| placed.widget == widget && placed.index == index)
                .map(|placed| placed.x + placed.w / 2.0)
        });
        let Some(menu) = self
            .menu
            .as_mut()
            .filter(|menu| menu.has_icons() && menu.is_open())
        else {
            return;
        };
        if let Some(anchor) = followed {
            menu.follow(anchor);
        }
        let icons = self.cache.values().find_map(|cached| {
            cached
                .drawn
                .icons
                .as_ref()
                .filter(|(source, _)| *source == menu.source)
                .map(|(_, icons)| icons)
        });
        match icons {
            Some(icons) if !icons.is_empty() => menu.sync_icons(icons),
            _ => self.close_menu(),
        }
    }

    /// Opens the menu of the icon in place `index` of the row below it, or closes it again.
    fn choose_icon(&mut self, index: usize) {
        let Some(menu) = &mut self.menu else {
            return;
        };
        let Some(key) = menu.icon(index).map(|icon| icon.key.clone()) else {
            return;
        };
        if menu.is_chosen(&key) {
            menu.unchoose();
            self.awaited_icon = None;
        } else if let Some(fetch) = menu.fetch(&key) {
            self.awaited_icon = Some((key, fetch()));
        } else if let Some(own_menu) = menu.icon(index).and_then(|icon| icon.own_menu.clone()) {
            let x = menu
                .icon_rect(index)
                .map_or(menu.rect[0], |rect| rect[0] + rect[2] / 2.0);
            self.close_menu();
            own_menu(Pointer { x }, &mut IslandUi { island: self });
        }
        self.dirty = true;
    }

    #[tracing::instrument(level = "trace", skip_all)]
    pub fn poll_menu(&mut self, cx: &mut Context<'_>) {
        if let Some((key, response)) = &mut self.awaited_icon
            && let Poll::Ready(root) = Pin::new(response).poll(cx)
        {
            let key = key.clone();
            self.awaited_icon = None;
            if let (Ok(Some(root)), Some(menu)) = (root, &mut self.menu)
                && !root.children.is_empty()
                && menu.is_open()
            {
                menu.choose(&key, root);
                self.last_frame.get_or_insert_with(Instant::now);
                self.dirty = true;
            }
        }
        let Some(awaited) = &mut self.awaited else {
            return;
        };
        let Poll::Ready(root) = Pin::new(&mut awaited.response).poll(cx) else {
            return;
        };
        if let Some(awaited) = self.awaited.take()
            && let Ok(Some(root)) = root
            && !root.children.is_empty()
            && self.stage.mode == Mode::Collapsed
            && !self.stage.fullscreen
        {
            match &mut self.menu {
                Some(menu) => menu.replace(awaited.source, root, awaited.pick, awaited.anchor),
                None => {
                    self.menu = Some(Menu::new(
                        awaited.source,
                        root,
                        awaited.pick,
                        awaited.anchor,
                    ));
                }
            }
            self.menu_home = awaited.home;
            self.menu_leave_at = None;
            self.awaited_icon = None;
            self.last_frame.get_or_insert_with(Instant::now);
            self.dirty = true;
        }
    }

    #[tracing::instrument(level = "trace", skip_all)]
    fn measure_locals(&mut self, painter: &mut Painter) {
        let painter = std::cell::RefCell::new(painter);
        let lines = |text: &str, size: f32, width: f32| {
            painter
                .borrow_mut()
                .wrapped_count(crate::theme::FONT, text, size, width)
        };
        let changed: Vec<&'static str> = self
            .stage
            .locals
            .iter_mut()
            .filter_map(|(name, local)| local.measure(&Measure::new(&lines)).then_some(*name))
            .collect();
        for name in changed {
            self.local_changed(name);
        }
    }

    fn still(&self, local_still: impl Fn(&dyn AnyLocal) -> bool) -> bool {
        self.stage.still(local_still)
            && self.stand.is_settled()
            && self.strip.is_settled()
            && self.menu.as_ref().is_none_or(Menu::is_settled)
            && self.bubble.is_settled()
            && self.carry.is_settled()
            && self
                .eases
                .values()
                .flat_map(HashMap::values)
                .all(Spring::is_settled)
            && self.grips.values().all(Spring::is_settled)
            && self.panel_glass.values().all(Glass::is_settled)
            && self.bar_glass.is_settled()
            && self.chrome_glass.is_settled()
            && self
                .overs
                .values()
                .all(|over| over.pull == 0.0 && over.stretch.is_settled())
            && self.glides.is_empty()
            && self.growing.values().all(Growing::is_settled)
            && self.stretch.is_settled()
            && self
                .rises
                .values()
                .flat_map(HashMap::values)
                .all(Spring::is_settled)
            && !self
                .built
                .values()
                .any(|built| built.morphs.iter().any(MorphText::is_running))
            && !self
                .cache
                .values()
                .any(|cached| cached.drawn.morphs.iter().any(MorphText::is_running))
    }

    fn feature_pace(&self) -> Option<Duration> {
        if self.still(|local| local.is_settled() || local.is_drifting()) {
            Some(TICK)
        } else {
            self.still(|local| local.is_settled() || local.is_drifting() || local.is_brisk())
                .then_some(BRISK)
        }
    }

    /// Redraws the widgets of features still moving, whose locals only they know the look of.
    /// Only as often as the slowest pace their motion allows, so a frame drawn sooner for
    /// something else, such as a beam, moves just that.
    #[tracing::instrument(level = "trace", skip_all)]
    fn forget_unsettled(&mut self) {
        let moving: Vec<&'static str> = self
            .stage
            .locals
            .iter()
            .filter(|(_, local)| !local.is_settled())
            .map(|(name, _)| *name)
            .collect();
        let pace = self
            .stage
            .locals
            .iter()
            .filter(|(_, local)| !local.is_settled())
            .map(|(_, local)| {
                if local.is_drifting() {
                    Some(TICK)
                } else if local.is_brisk() {
                    Some(BRISK)
                } else {
                    None
                }
            })
            .try_fold(TICK, |slowest, pace| pace.map(|pace| slowest.min(pace)));
        if !moving.is_empty()
            && let Some(pace) = pace
            && self.shown_at + self.frame_time / 2 < self.moved_at + self.on_beat(pace)
        {
            return;
        }
        self.moved_at = self.shown_at;
        let settling = std::mem::replace(&mut self.moving, moving.clone());
        let names = moving.into_iter().chain(settling);
        for name in names {
            self.note_change(name);
            self.forget_widgets_of(name);
        }
    }

    pub fn next_wake(&self) -> Option<Instant> {
        let hidden = self.stage.hidden();
        let widgets = self
            .cache
            .values()
            .filter(|_| !hidden)
            .filter_map(|cached| cached.redraw_at);
        let tip = self
            .tip
            .as_ref()
            .filter(|tip| tip.since.elapsed() < TIP_DELAY)
            .map(|tip| tip.since + TIP_DELAY);
        let waiting = !self.turn.ready();
        let pace = self
            .pace
            .filter(|_| !waiting)
            .map(|pace| self.drew_at + pace);
        let refresh = self
            .refresh
            .filter(|_| !waiting)
            .map(|every| self.refreshed + self.on_beat(every));
        widgets
            .chain(tip)
            .chain(pace)
            .chain(refresh)
            .chain(self.leave_at)
            .chain(self.reach_until)
            .chain(self.menu_leave_at)
            .chain(self.redraw_at)
            .chain(self.turn.again())
            .chain(self.stage.next_due())
            .chain(self.warm_at())
            .min()
    }

    /// Whatever has come due: a feature's time, or a widget that moves.
    #[tracing::instrument(level = "trace", skip_all)]
    pub fn tick(&mut self, now: Instant) {
        if self.sunk && !self.stage.sunk() {
            self.turn.unseen();
        }
        if self.turn.elapse(now) {
            tracing::trace!(target: "island::frames", reason = "turn", "tick dirty");
            self.dirty = true;
        }
        if self.leave_at.is_some_and(|at| at <= now) {
            self.leave_at = None;
            self.set_mode(Mode::Collapsed);
        }
        if self.menu_leave_at.is_some_and(|at| at <= now) {
            self.close_menu();
        }
        if self.reach_until.is_some_and(|at| at <= now) {
            self.reach_until = None;
            self.dirty = true;
        }
        if self.redraw_at.is_some_and(|at| at <= now) {
            self.redraw_at = None;
            self.stale = true;
            tracing::trace!(target: "island::frames", reason = "redraw_at", "tick dirty");
            self.dirty = true;
        }
        for name in self.stage.elapse(now) {
            self.local_changed(name);
        }
        if !self.stage.hidden() {
            let before = self.cache.len();
            self.cache.retain(|kind, cached| {
                let due = cached.redraw_at.is_some_and(|at| at <= now);
                if due {
                    tracing::trace!(
                        target: "island::frames",
                        widget = kind.0,
                        moving = cached.moving,
                        "widget due"
                    );
                }
                !due
            });
            if self.cache.len() != before {
                tracing::trace!(target: "island::frames", reason = "widget due", "tick dirty");
                self.dirty = true;
            }
        }
        if self.pace.is_some_and(|pace| self.drew_at + pace <= now) {
            tracing::trace!(target: "island::frames", reason = "pace", "tick dirty");
            self.dirty = true;
        }
        if self
            .refresh
            .is_some_and(|every| self.refreshed + self.on_beat(every) <= now)
        {
            self.stale = true;
            self.dirty = true;
        }
        if self
            .tip
            .as_ref()
            .is_some_and(|tip| tip.since + TIP_DELAY <= now)
        {
            self.dirty = true;
        }
    }

    fn panel_sprites(&mut self, clip: [f32; 4], out: &mut Vec<Sprite>) {
        let scale = self.scale;
        let collapsed = self.stage.mode == Mode::Collapsed;
        let active = self.stage.active_layer();
        let width = self.stage.morph.slide_width;
        let seconds = self
            .shown_at
            .saturating_duration_since(self.started)
            .as_secs_f32();
        let pulse_shown = pulsed((seconds / PULSE.as_secs_f32()).fract());
        for (layer, built) in &self.built {
            let layer = *layer;
            let faded = self.stage.morph.layers[layer].value().clamp(0.0, 1.0);
            let slide = &self.stage.morph.slides[layer];
            let opacity = if slide.is_settled() || collapsed {
                faded
            } else {
                1.0
            };
            if opacity <= 0.001 {
                continue;
            }
            let rest = (
                ((SURFACE_W - built.width) / 2.0 * scale).round() / scale,
                self.look.top,
            );
            let off = (slide.value() * width, -(1.0 - opacity) * CONTENT_DRIFT);
            let (x, y) = (rest.0 + off.0, rest.1 + off.1);
            if Some(layer) == active {
                self.panel_at = (x, y);
            }
            let first = out.len();
            let laid_above = built.above.unwrap_or(built.sprites.len());
            let kept = built.kept();
            match &built.kept {
                Some(indices) => out.extend(indices.iter().map(|&at| built.sprites[at as usize])),
                None => out.extend(built.sprites.iter().copied()),
            }
            let above = kept.range(0, laid_above).end;
            let own = &mut out[first..];
            let eases = self.eases.get(&layer);
            if let Some(springs) = eases {
                for ease in &built.eases {
                    let Some(spring) = springs.get(&ease.key) else {
                        continue;
                    };
                    if let Some(range) = kept.whole(ease.from, ease.to) {
                        panel::ease_sprites(ease, spring.value(), scale, &mut own[range]);
                    }
                }
            }
            built.scroll_sprites(&self.offsets, own);
            let local = self
                .pointer
                .filter(|_| Some(layer) == active)
                .map(|pointer| (pointer.0 - x, pointer.1 - y));
            let hovered = local.and_then(|local| built.answering(local, |hit| hit.hover.is_some()));
            if let Some((tint, sprites)) = hovered.and_then(|hit| hit.lit.as_ref()) {
                for &(from, to) in sprites.iter().filter(|(_, to)| *to <= laid_above) {
                    for sprite in &mut own[kept.range(from, to)] {
                        sprite.color = *tint;
                    }
                }
            }
            let held = Some(layer) == active && self.holding(true);
            let glass = self.panel_glass.entry(layer).or_default();
            glass.begin(local);
            let mut glassed = Vec::new();
            for hit in &built.hits {
                let Some(fill) = hit.hover.and_then(|fill| kept.at(fill)) else {
                    continue;
                };
                let over = hovered.is_some_and(|hovered| std::ptr::eq(hovered, hit));
                let row = hit.list.map(|(_, row)| row);
                let key = row.or(hit.typing).unwrap_or_else(|| pane_key(hit.raw));
                let list = hit.list.map(|(list, _)| list);
                if let Some(lit) = glass.lit(key, list, own[fill], over, held) {
                    own[fill] = lit;
                    glassed.push(fill);
                }
            }
            for &(key, at, tone) in &built.glazed {
                if let Some(at) = kept.at(at) {
                    let strength = own[at].color[3];
                    own[at] = glass.glazed(key, own[at], held, tone).faded(strength);
                }
            }
            glass.finish();
            for surface in built.surfaces.iter().filter(|surface| !surface.drops) {
                let out_now = self
                    .growing
                    .get(&surface.key)
                    .is_some_and(|growing| growing.open || growing.grown.value().abs() > 0.01);
                if let Some((from, to)) = surface.chip.filter(|_| out_now) {
                    for sprite in &mut own[kept.range(from, to)] {
                        sprite.color = [0.0; 4];
                    }
                }
            }
            for area in &built.scrolling {
                let stretch = self.stretch_of(&area.key);
                if stretch != 0.0 {
                    for sprite in &mut own[kept.range(area.from, area.to)] {
                        sprite.rect[1] += stretch;
                    }
                }
            }
            if let Some(held) = &self.pressed
                && held.panel
                && Some(layer) == active
                && held.sprites.1 <= laid_above
            {
                let range = kept.range(held.sprites.0, held.sprites.1);
                if !glassed.iter().any(|at| range.contains(at)) {
                    for sprite in &mut own[range] {
                        *sprite = sprite.faded(HELD_DIM);
                    }
                }
            }
            for reveal in built
                .reveals
                .iter()
                .filter(|reveal| reveal.to <= laid_above)
            {
                let shown = built
                    .anchors
                    .get(&reveal.group)
                    .is_some_and(|rect| local.is_some_and(|local| inside(*rect, local)));
                if !shown {
                    for sprite in &mut own[kept.range(reveal.from, reveal.to)] {
                        *sprite = sprite.faded(0.0);
                    }
                }
            }
            for &(from, to) in built.pulsing.iter().filter(|(_, to)| *to <= laid_above) {
                for sprite in &mut own[kept.range(from, to)] {
                    *sprite = sprite.faded(pulse_shown);
                }
            }
            for track in &built.sliding {
                if self.pulled == Some(track.key)
                    && let Some(range) = kept.whole(track.from, track.to)
                {
                    panel::pulled_sprites(track.rect, self.stretch.value(), &mut own[range]);
                }
            }
            if let Some(risen) = self.rises.get(&layer) {
                for rise in built.rises.iter().filter(|rise| rise.to <= laid_above) {
                    let Some(spring) = risen.get(&rise.key) else {
                        continue;
                    };
                    let shown = spring.value().clamp(0.0, 1.0);
                    for sprite in &mut own[kept.range(rise.from, rise.to)] {
                        *sprite = sprite
                            .glided((0.0, 0.0), (0.0, (1.0 - shown) * CONTENT_DRIFT), scale)
                            .faded(shown);
                    }
                }
            }
            let (shown_w, shown_h) = (self.stage.morph.w.value(), self.stage.morph.h.value());
            let shown = [(built.width - shown_w) / 2.0, 0.0, shown_w, shown_h];
            panel::grow_sprites(built, shown, &mut out[first..first + above]);
            let over = out.split_off(first + above);
            for chart in &built.charts {
                let phase = chart.phase.map_or(1.0, Phase::now);
                panel::chart_sprites(chart, phase, 1.0 / scale, out);
            }
            for countdown in &built.countdowns {
                let gone = self
                    .countdowns
                    .get(&countdown.key)
                    .filter(|_| !countdown.running.is_zero())
                    .map_or(0.0, |since| {
                        since.elapsed().as_secs_f32() / countdown.running.as_secs_f32()
                    });
                panel::countdown_sprites(countdown, gone, out);
            }
            for marquee in &built.marquees {
                match marquee.hover {
                    Some(_) => {
                        let glided = self
                            .glides
                            .get(&marquee.key)
                            .map_or(0.0, |since| since.elapsed().as_secs_f32());
                        panel::marquee_sprites(marquee, glided, panel::glided(glided), out);
                    }
                    None => panel::marquee_sprites(marquee, seconds, 1.0, out),
                }
            }
            for (rect, clip) in built.carets.iter().filter(|_| built.grow.is_none()) {
                out.push(panel::caret_sprite(*rect, *clip, seconds));
            }
            for morph in built.morphs.iter().filter(|_| built.grow.is_none()) {
                panel::morph_sprites(morph, out);
            }
            // Drawn apart from the grow, which moves and fades only the sprites it holds, so while a
            // view grows they would hang where they were laid out over both pages.
            let growing = built.grow.is_some();
            for pulse in built.pulses.iter().filter(|_| !growing) {
                out.push(panel::pulse_sprite(pulse, seconds));
            }
            for beamed in built.beams.iter().filter(|_| !growing) {
                let shone = self
                    .panel_beams
                    .entry(beamed.key)
                    .or_default()
                    .shine(beamed.busy, self.shown_at);
                if let Some((phase, strength)) = shone {
                    self.beaming = true;
                    let from = out.len();
                    panel::beam_sprites(
                        beamed.rect,
                        beamed.radius,
                        phase,
                        strength * beamed.fade,
                        out,
                    );
                    if let Some(clip) = &beamed.clip {
                        for sprite in &mut out[from..] {
                            *sprite = sprite.within(*clip);
                        }
                    }
                }
            }
            for track in &built.sliding {
                let (Some(grip), Some((fill, _))) = (self.grips.get(&track.key), track.fill) else {
                    continue;
                };
                let tall = grip.value().max(0.0);
                if tall <= 0.5 {
                    continue;
                }
                let level = eases
                    .and_then(|springs| springs.get(&fill))
                    .map_or(0.0, |spring| spring.value().clamp(0.0, 1.0));
                let wide = HANDLE_W + ((tall - HOVER_H) / (HELD_H - HOVER_H)).clamp(0.0, 1.0);
                let pull = if self.pulled == Some(track.key) {
                    self.stretch.value()
                } else {
                    0.0
                };
                let x = track.rect[0] + pull.min(0.0) + (track.rect[2] + pull.abs()) * level
                    - wide / 2.0;
                let y = track.rect[1] + (track.rect[3] - tall) / 2.0;
                out.push(Sprite::shadow(
                    [x - 3.0, y - 2.0, wide + 6.0, tall + 6.0],
                    [0.0, 0.0, 0.0, 0.25],
                    wide / 2.0,
                    3.0,
                    1.0,
                ));
                out.push(Sprite::shape(
                    [x, y, wide, tall],
                    color(TEXT),
                    wide / 2.0,
                    2.0,
                ));
            }
            let inner = out.len();
            for area in &built.scrolling {
                let stretch = self.stretch_of(&area.key);
                panel::pulled_along(&mut out[first + above..inner], area.rect, stretch);
            }
            for surface in &built.surfaces {
                if let Some(growing) = self.growing.get(&surface.key) {
                    panel::surface_sprites(
                        surface,
                        &over,
                        laid_above,
                        (growing.left.value(), growing.width.value()),
                        (growing.grown.value(), growing.revealed.value()),
                        out,
                    );
                }
            }
            let mut shown = first;
            for at in first..inner {
                let sprite = out[at].glided(rest, off, scale).faded(opacity).within(clip);
                if sprite.seen() {
                    out[shown] = sprite;
                    shown += 1;
                }
            }
            out.drain(shown..inner);
            for sprite in &mut out[shown..] {
                *sprite = sprite.glided(rest, off, scale).faded(opacity);
            }
        }
    }

    /// Moves what scrolls in `key` to its offset, laying the panel out again only if it holds
    /// something drawn apart from its sprites.
    fn rescrolled(&mut self, key: &SharedString) {
        self.dirty = true;
        let Some(layer) = self.stage.active_layer() else {
            return;
        };
        let Some(built) = self.built.get_mut(&layer) else {
            return;
        };
        if built
            .scrolling
            .iter()
            .any(|area| &area.key == key && area.rebuilds)
        {
            self.stale = true;
        } else {
            built.rescroll(&self.offsets);
        }
    }

    /// How far what scrolls in `key` is pulled past its end.
    fn stretch_of(&self, key: &SharedString) -> f32 {
        self.overs.get(key).map_or(0.0, |over| over.stretch.value())
    }

    fn chrome_sprites(
        &mut self,
        glyphs: &Glyphs,
        painter: &mut Painter,
        gpu: &Gpu,
        clip: [f32; 4],
        out: &mut Vec<Sprite>,
    ) {
        let opacity = self.stage.morph.chrome.value().clamp(0.0, 1.0);
        self.chrome.clear();
        if opacity <= 0.001 {
            self.chrome_glass.begin(None);
            self.chrome_glass.finish();
            return;
        }
        let scale = self.scale;
        let x = ((SURFACE_W - self.strip.width()) / 2.0 * scale).round() / scale;
        let y = self.look.top + INSET;
        let drift = -(1.0 - opacity) * CONTENT_DRIFT;
        let goal = self.width_goal();
        let rest = ((SURFACE_W + goal) / 2.0 * scale).round() / scale;
        let right = (rest - INSET, self.body[0] + self.body[2] - rest);
        let held = self.holding(false);
        let mut chrome = Chrome {
            strip: &self.strip,
            glyphs,
            painter,
            gpu,
            scale,
            pointer: self.pointer,
            glass: &mut self.chrome_glass,
            held,
        };
        let first = out.len();
        let hits = chrome.draw(x, y, right, out);
        for sprite in &mut out[first..] {
            *sprite = sprite
                .glided((0.0, 0.0), (0.0, drift), scale)
                .within(clip)
                .faded(opacity);
        }
        self.chrome = hits;
    }

    /// How wide the island is once it stops moving.
    fn width_goal(&self) -> f32 {
        let folds = self.stage.mode == Mode::Collapsed
            && !self.stage.hidden()
            && !self.stage.fullscreen
            && !self.stage.held.is_settled();
        if folds {
            collapsed_width(self.bar_width(true), self.stage.hovered)
        } else {
            self.stage.morph.w.target()
        }
    }

    #[tracing::instrument(level = "trace", skip_all)]
    fn compose(&mut self, glyphs: &Glyphs, painter: &mut Painter, gpu: &Gpu) -> Vec<Sprite> {
        let viewport = SURFACE_W;
        let w = self.stage.morph.w.value();
        let h = self.stage.morph.h.value();
        let top = self.look.top;
        let scale = self.scale;
        let goal = self.width_goal();
        let x = ((viewport - goal) / 2.0 * scale).round() / scale + (goal - w) / 2.0;
        self.body = [x, top, w, h];
        let (radius, power) = self.look.corner;
        let radius = radius.min(h / 2.0);
        let mut sprites = std::mem::take(&mut self.frame);
        sprites.clear();
        self.beaming = false;
        if w < 1.0 || h < 1.0 {
            self.placed.clear();
            self.bubble.unplace();
            self.chain = NO_CHAIN;
            self.splits.clear();
            self.drip_shape = [0.0; 4];
            return sprites;
        }

        self.place_menu(painter);
        let mut body = self.body;
        let strength = self.look.shadow;
        let merge = self.merge(radius);
        self.merge = merge;
        let (reach, _) = self.stand.shift(scale);
        let room = (-reach, viewport + reach);
        let open = self.stage.mode != Mode::Collapsed;
        let shaped = self.bar_shaped();
        let mut chain = self
            .bubble
            .chain(body, self.look.bubble, room, (open, shaped), scale);
        if self.stage.perching() && !chain.is_empty() {
            let left = chain.iter().fold(body[0], |left, split| left.min(split.x));
            let right = chain.iter().fold(body[0] + body[2], |right, split| {
                right.max(split.x + split.width)
            });
            let dx = ((viewport - (left + right)) / 2.0 * scale).round() / scale;
            if dx != 0.0 {
                body[0] += dx;
                self.bubble.shift_view(dx, &mut chain);
            }
        }
        self.body = body;
        self.chain = chain_of(&chain);
        self.splits.clone_from(&chain);
        let drip = self.drip.take();
        if let Some(drip) = &drip {
            self.chain[2 * MAX_DROPS] = drip.shape;
        }
        self.drip_shape = drip.as_ref().map_or([0.0; 4], |drip| drip.shape);
        let merge = merge.or_else(|| (!chain.is_empty() || drip.is_some()).then(Merge::default));
        let corner = (radius, power);
        let fade = self.stage.morph.layers[COLLAPSED_LAYER]
            .value()
            .clamp(0.0, 1.0);
        let vanish = if self.stage.fading() { fade } else { 1.0 };
        let faded = |paint: [f32; 4]| paint.map(|channel| channel * vanish);
        if strength > 0.0 {
            let shade = faded([0.0, 0.0, 0.0, 0.35 * strength]);
            let line = faded([0.0, 0.0, 0.0, 0.3 * strength]);
            match &merge {
                Some(merge) => {
                    sprites.push(Sprite::merged_shadow(
                        body,
                        shade,
                        corner,
                        merge,
                        (15.0, 10.0),
                    ));
                    sprites.push(Sprite::merged(body, line, corner, merge, MERGED_OUTLINE));
                }
                None => {
                    sprites.push(Sprite::drop_shadow(body, shade, radius, 15.0, 10.0));
                    sprites.push(Sprite::ring(
                        [body[0] - 1.0, body[1] - 1.0, body[2] + 2.0, body[3] + 2.0],
                        line,
                        radius + 1.0,
                        power,
                    ));
                }
            }
        }
        let glass = faded(color(SURFACE).map(|channel| channel * self.look.opacity));
        let edge = faded(tinted(SURFACE1, SURFACE_BORDER_ALPHA));
        match &merge {
            Some(merge) => {
                sprites.push(Sprite::merged(body, glass, corner, merge, MERGED_FILL));
            }
            None => sprites.push(Sprite::shape(body, glass, radius, power)),
        }
        let border = self.look.border;
        if border > 0.0 {
            sprites.push(
                match &merge {
                    Some(merge) => Sprite::merged(body, edge, corner, merge, MERGED_RIM),
                    None => Sprite::ring(body, edge, radius, power),
                }
                .lined(border),
            );
        }

        self.content = sprites.len();
        self.row.clear();
        // Over a fullscreen window only what is kept there shows: no glow and no rims.
        let whole = !self.stage.hidden() && !self.stage.perching();
        if self.look.glow > 0.0 && fade > 0.001 && self.aura.is_lit() && whole {
            let reach = merge.as_ref().map_or(body[3], |merge| {
                (merge.hang[1] + merge.hang[3] - body[1]).max(body[3])
            });
            let area = [body[2], reach];
            let due = self.aura_shown.is_none_or(|(_, made, at)| {
                made.elapsed() + self.frame_time / 2 >= self.on_beat(TICK) || at != area
            });
            if due {
                if self.aura_room.is_none() {
                    self.aura_room = painter.glow_room();
                }
                let part = AuraPart {
                    field: (body[2], body[3]),
                    offset: (0.0, 0.0),
                };
                let light = self.aura.pixels_of(body[2], reach, self.look.glow, part);
                self.aura_shown = self
                    .aura_room
                    .and_then(|room| painter.glow(gpu, room, light))
                    .map(|uv| (uv, Instant::now(), area));
            }
            if let Some((uv, _, _)) = self.aura_shown {
                sprites.push(match &merge {
                    Some(merge) => Sprite::merged_glow(body, uv, fade, corner, merge),
                    None => Sprite::soft(body, uv, [fade; 4], radius, power),
                });
            }
        }
        if fade > 0.001 && whole {
            let menu = merge.as_ref().map_or(1.0, |merge| {
                (1.0 - merge.hang[3] / RIM_MENU_FADE).clamp(0.0, 1.0)
            });
            for rim in self.rims() {
                // The menu hangs from the bottom.
                let under = if rim.edge == Edge::Bottom { menu } else { 1.0 };
                sprites.extend(rim::draw(&rim, body, radius, fade * under));
            }
        }
        self.placed.clear();
        let clip = [body[0], body[1], body[0] + body[2], body[1] + body[3]];
        if let Some(Dripped {
            shape,
            picture: Some(picture),
            side,
            opacity,
        }) = &drip
            && *side > 0.5
            && *opacity > 0.001
        {
            let from = sprites.len();
            let rect = [shape[0] - side / 2.0, shape[1] - side / 2.0, *side, *side];
            painter.picture(gpu, picture, Framing::Contain, rect, scale, &mut sprites);
            for sprite in &mut sprites[from..] {
                *sprite = sprite.faded(*opacity * fade);
            }
        }
        let mut marks: Vec<Mark> = Vec::new();
        if fade > 0.001 {
            let shown: Vec<_> = self.shown(false).collect();
            let edge = bar::edge(&self.stage.layout);
            let content = self.bar_width(false);
            let perching = self.stage.perching();
            let settled = self.bar_width(true);
            let (origin, rest_origin) = if perching {
                let at = (body[0] + ((body[2] - content) / 2.0).max(0.0)) * scale;
                let at = at.round() / scale;
                (at, at)
            } else {
                let at = ((viewport - settled) / 2.0 * scale).round() / scale;
                (at + (settled - content) / 2.0, at)
            };
            let start = origin + edge;
            let rest_row = top + (COLLAPSED_H - WIDGET_H) / 2.0;
            let row = rest_row + ((h - COLLAPSED_H) / 2.0).max(0.0);
            // Where each widget is once the bar stops moving.
            let rests: Vec<f32> = self
                .shown(true)
                .scan(rest_origin + edge, |at, (_, width, _, _)| {
                    let here = *at;
                    *at += width;
                    Some(here)
                })
                .collect();
            let collapsed = self.stage.mode == Mode::Collapsed;
            let held = self.holding(false);
            self.bar_glass.begin(self.pointer);
            sprites.extend(self.set_tint(&shown, (start, row), held));
            let mut at = start;
            for ((kind, width, presence, rest), settles) in shown.iter().zip(rests) {
                let settles = if perching { at } else { settles };
                let place = |sprite: &Sprite, slide: f32| {
                    sprite.glided(
                        (settles, rest_row),
                        (at - settles + slide, row - rest_row),
                        scale,
                    )
                };
                let tint = self.hover_tint(*kind, (at, row), held);
                let Some(cached) = self.cache.get(kind) else {
                    continue;
                };
                let fold = if self.stage.perching() {
                    clip
                } else {
                    [at, row, at + width, row + WIDGET_H]
                };
                self.row.push((*kind, [at, row, *width, WIDGET_H]));
                let opacity = fade
                    * if *rest <= 0.0 && !self.stage.perching() {
                        smoothstep(*presence)
                    } else {
                        1.0
                    };
                for (index, hit) in cached.drawn.hits.iter().enumerate() {
                    if !collapsed {
                        break;
                    }
                    self.placed.push(Placed {
                        widget: *kind,
                        index,
                        x: at + hit.rect[0],
                        y: row,
                        w: hit.rect[2],
                    });
                }
                sprites.extend(tint);
                let carried: Vec<(usize, usize)> = cached
                    .drawn
                    .marks
                    .iter()
                    .filter(|mark| self.carry.hides(&mark.key, mark.home))
                    .map(|mark| mark.sprites)
                    .collect();
                marks.extend(cached.drawn.marks.iter().map(|mark| {
                    let mut mark = mark.clone().moved(at, row);
                    mark.opacity *= opacity;
                    mark
                }));
                if let Some((middle, drip)) = &cached.drawn.drip {
                    let centre = row + WIDGET_H / 2.0;
                    self.drip = Some(Dripped {
                        shape: [at + middle, centre + drip.below, drip.radius, drip.blend],
                        picture: drip.picture.clone(),
                        side: drip.side,
                        opacity: drip.opacity * opacity,
                    });
                }
                let rev = self.stage.perches.reveal(kind.0);
                let c1 = (self.stage.perching() && rev < 0.999)
                    .then(|| cached.drawn.lead)
                    .flatten();
                let slide = -(1.0 - rev) * fold::C1_SLIDE;
                let text_fade = crate::math::smooth(0.0, fold::C1_FADE_END, rev);
                let text_clip = c1.map(|(_, lead_right)| {
                    [(at + lead_right).max(clip[0]), clip[1], clip[2], clip[3]]
                });
                sprites.extend(
                    cached
                        .drawn
                        .sprites
                        .iter()
                        .enumerate()
                        .filter(|(index, _)| {
                            !carried
                                .iter()
                                .any(|(from, to)| (*from..*to).contains(index))
                        })
                        .map(|(index, sprite)| match (c1, text_clip) {
                            (Some((lead_end, _)), Some(text_clip)) if index >= lead_end => {
                                place(sprite, slide)
                                    .within(text_clip)
                                    .faded(opacity * text_fade)
                            }
                            _ => place(sprite, 0.0).within(fold).within(clip).faded(opacity),
                        }),
                );
                let turning = sprites.len();
                for morph in &cached.drawn.morphs {
                    panel::morph_sprites(morph, &mut sprites);
                }
                let morph_end = sprites.len();
                if let Some((busy, rect)) = cached.drawn.busy {
                    let shone = self
                        .bar_beams
                        .entry(*kind)
                        .or_default()
                        .shine(busy, self.shown_at);
                    if let Some((phase, strength)) = shone {
                        self.beaming = true;
                        panel::beam_sprites(
                            rect,
                            crate::ui::CONTROL_RADIUS,
                            phase,
                            strength,
                            &mut sprites,
                        );
                    }
                }
                match (c1, text_clip) {
                    (Some(_), Some(text_clip)) => {
                        for sprite in &mut sprites[turning..morph_end] {
                            *sprite = place(sprite, slide)
                                .within(text_clip)
                                .faded(opacity * text_fade);
                        }
                        for sprite in &mut sprites[morph_end..] {
                            *sprite = place(sprite, 0.0).within(fold).within(clip).faded(opacity);
                        }
                    }
                    _ => {
                        for sprite in &mut sprites[turning..] {
                            *sprite = place(sprite, 0.0).within(fold).within(clip).faded(opacity);
                        }
                    }
                }
                at += width;
            }
            self.bar_glass.finish();
        } else {
            self.bar_glass.begin(None);
            self.bar_glass.finish();
        }
        self.panel_sprites(clip, &mut sprites);
        self.chrome_sprites(glyphs, painter, gpu, clip, &mut sprites);
        if let Some(menu) = &self.menu {
            marks.extend(menu.marks.iter().cloned());
        }
        self.carry.aim(&marks);
        if let Some(menu) = &mut self.menu {
            menu.hidden = menu
                .icon_keys()
                .filter(|key| self.carry.hides(key, Home::Menu))
                .map(str::to_owned)
                .collect();
        }
        self.menu_sprites(painter, gpu, &mut sprites);
        self.carry
            .sprites(&marks, painter, gpu, scale, &mut sprites);
        let perching = self.stage.perching();
        self.bubble.sprites(
            &self.carried,
            scale,
            |name| {
                if perching {
                    self.stage.perches.reveal(name)
                } else {
                    1.0
                }
            },
            &mut sprites,
        );
        self.retip();
        self.tip_sprites(painter, gpu, &mut sprites);
        sprites
    }

    /// The menu hanging from the bar this frame, and how it blends into it: never so softly that the
    /// blend reaches the bar's rounded ends.
    fn merge(&self, radius: f32) -> Option<Merge> {
        let menu = self.menu.as_ref()?;
        let hang = menu.rect;
        if hang[3] < 0.5 || hang[2] < 1.0 {
            return None;
        }
        let (rounding, blend) = menu.blend();
        let body = self.body;
        let room = (hang[0] - body[0] - radius).min(body[0] + body[2] - radius - hang[0] - hang[2]);
        Some(Merge {
            hang,
            radius: rounding,
            blend: blend.min((2.0 * room).max(menu::SOFT_OPEN)),
        })
    }

    /// Where the menu hangs this frame, so what is cut round it fits it.
    fn place_menu(&mut self, painter: &mut Painter) {
        let body = self.body;
        let radius = self.look.corner.0.min(body[3] / 2.0);
        let scale = self.scale;
        let rest_w = self.bar_width(true).min(body[2]);
        let rest_x = ((SURFACE_W - rest_w) / 2.0 * scale).round() / scale;
        if let Some(menu) = &mut self.menu {
            let edges = (
                rest_x + radius + crate::menu::FILLET,
                rest_x + rest_w - radius - crate::menu::FILLET,
                body[1] + body[3],
            );
            menu.place(edges, painter, scale);
        }
    }

    fn menu_sprites(&mut self, painter: &mut Painter, gpu: &Gpu, out: &mut Vec<Sprite>) {
        let (pointer, scale) = (self.pointer, self.scale);
        let held = self.holding(false);
        if let Some(menu) = &mut self.menu {
            menu.draw(pointer, held, painter, gpu, scale, out);
        }
    }

    /// The hover on each set of widgets side by side, which show it together.
    fn set_tint(
        &mut self,
        shown: &[(Widget, f32, f32, f32)],
        (start, row): (f32, f32),
        held: bool,
    ) -> Vec<Sprite> {
        let group = &self.stage.layout.group;
        let widths = shown
            .iter()
            .map(|(kind, width, ..)| (group.contains(kind), *width));
        let found = sets(widths, start);
        let inset = self.stage.layout.spacing / 2.0;
        let pointer = self.pointer;
        let mut lit = Vec::new();
        for (place, (x, w)) in found.into_iter().enumerate() {
            let over = pointer.is_some_and(|at| inside([x, row, w, WIDGET_H], at));
            let shape = Sprite::shape(
                [x + inset, row, w - 2.0 * inset, WIDGET_H],
                [0.0; 4],
                CONTROL_RADIUS,
                2.0,
            );
            let pane = BarPane::Set(place);
            lit.extend(self.bar_glass.lit(pane, None, shape, over, held));
        }
        lit
    }

    /// The hover on each of `kind`'s hits that shows one.
    fn hover_tint(&mut self, kind: Widget, (at, row): (f32, f32), held: bool) -> Vec<Sprite> {
        let Some(cached) = self.cache.get(&kind) else {
            return Vec::new();
        };
        let over = self.pointer.and_then(|pointer| {
            cached.drawn.hits.iter().rposition(|hit| {
                inside([at + hit.rect[0], row, hit.rect[2], hit.rect[3]], pointer)
                    && !matches!(hit.tint, Tint::None)
            })
        });
        let mut lit = Vec::new();
        for (index, hit) in cached.drawn.hits.iter().enumerate() {
            let shape = match hit.tint {
                Tint::None => continue,
                Tint::Control(inset) => Sprite::shape(
                    [
                        at + hit.rect[0] + inset,
                        row,
                        hit.rect[2] - 2.0 * inset,
                        WIDGET_H,
                    ],
                    [0.0; 4],
                    CONTROL_RADIUS,
                    2.0,
                ),
            };
            let pane = BarPane::Hit(kind, index);
            let over = over == Some(index);
            lit.extend(self.bar_glass.lit(pane, None, shape, over, held));
        }
        lit
    }

    fn tip_sprites(&self, painter: &mut Painter, gpu: &Gpu, out: &mut Vec<Sprite>) {
        let Some(tip) = &self.tip else {
            return;
        };
        if tip.since.elapsed() < TIP_DELAY || tip.text.is_empty() {
            return;
        }
        tooltip::sprites(painter, gpu, &tip.text, tip.at, self.scale, out);
    }

    /// Has the droplets follow the widgets that asked for one.
    #[tracing::instrument(level = "trace", skip_all)]
    fn sync_droplets(&mut self) {
        let edge = bar::edge(&self.stage.layout);
        let open = match self.stage.mode {
            Mode::Open(Panel::Feature(name)) => Some(name),
            _ => None,
        };
        // Over a fullscreen window only those kept there stand.
        let fullscreen = self.stage.fullscreen;
        let carried: Vec<(Widget, f32)> = self
            .stage
            .layout
            .widgets()
            .filter(|Widget(name)| !fullscreen || self.stage.perched.contains(name))
            .filter_map(|kind| {
                let (drawn, live) = self.carried.get(&kind)?;
                live.then(|| {
                    let width = (drawn.width + 2.0 * edge).ceil();
                    let width = if fullscreen {
                        width.max(COLLAPSED_H)
                    } else {
                        width
                    };
                    (kind, width)
                })
            })
            .collect();
        let inside: Vec<Widget> = carried
            .iter()
            .map(|(kind, _)| *kind)
            .filter(|Widget(name)| {
                open.is_some_and(|open| {
                    self.stage
                        .features
                        .owning(name)
                        .is_some_and(|feature| feature.name() == open)
                })
            })
            .collect();
        let taken = self.stage.hidden() || self.stage.stance().centered();
        let shown = (self.bar_shaped() || self.perch_shaped(), taken);
        self.bubble
            .aim(&carried, &inside, shown, self.stage.morph.sized);
    }

    /// The island is the bar, shown and at rest in its shape, so droplets may join it.
    fn bar_shaped(&self) -> bool {
        let morph = &self.stage.morph;
        self.stage.mode == Mode::Collapsed
            && !self.stage.fullscreen
            && (morph.h.value() - COLLAPSED_H).abs() < 1.5
            && (morph.w.value() - morph.w.target()).abs() < 3.0
    }

    /// Over a fullscreen window as the first droplet kept there, grown to its shape, so the rest
    /// may split off it.
    fn perch_shaped(&self) -> bool {
        let morph = &self.stage.morph;
        self.stage.perching()
            && (morph.h.value() - COLLAPSED_H).abs() < 1.5
            && (morph.w.value() - morph.w.target()).abs() < 3.0
    }

    /// Something needs drawing, and the compositor is ready for it.
    pub fn wants_frame(&self) -> bool {
        self.dirty && self.configured && self.turn.ready() && self.has_surface()
    }

    #[tracing::instrument(level = "trace", skip_all)]
    pub fn frame(
        &mut self,
        glyphs: &Glyphs,
        painter: &mut Painter,
        gpu: &Gpu,
        compositor: &CompositorState,
    ) {
        self.dirty = false;
        self.sync_monitor();
        let now = Instant::now() + self.beat.ahead();
        self.shown_at = now;
        let mut laps = Laps::start();
        let since = self.last_frame.map(|last| now - last);
        if let Some(gap) = since
            && gap > GAP
        {
            debug!(
                target: "island::frames",
                mode = ?self.stage.mode,
                gap = ?gap,
                "frame gap"
            );
        }
        let dt = since
            .map_or(Duration::ZERO, |gap| gap.min(MAX_STEP))
            .as_secs_f32();
        self.stage.advance(dt, now);
        for folded in self.stage.perches.advance(dt, now) {
            self.cache.remove(&Widget(folded));
        }
        self.stand.advance(dt, now);
        if self.look.glow > 0.0 {
            let levels = self
                .stage
                .features
                .iter()
                .find_map(|feature| feature.glow());
            self.aura
                .update(levels.as_deref().unwrap_or_default(), levels.is_some());
        }
        self.aim_grips();
        self.aim_glides();
        for over in self.overs.values_mut() {
            if over.pull != 0.0 {
                if over.last.is_some_and(|last| now - last < LET_GO) {
                    over.stretch.reset(rubber(over.pull, REACH));
                } else {
                    over.pull = 0.0;
                    over.stretch.retarget(0.0, SHAPE_SPRING);
                }
            }
            over.stretch.advance(dt, now);
        }
        let risen = self.rises.values_mut().flat_map(HashMap::values_mut);
        let eased = self.eases.values_mut().flat_map(HashMap::values_mut);
        let grown = self.growing.values_mut().flat_map(|growing| {
            [
                &mut growing.grown,
                &mut growing.revealed,
                &mut growing.left,
                &mut growing.width,
            ]
        });
        for spring in eased
            .chain(risen)
            .chain(self.grips.values_mut())
            .chain(grown)
        {
            spring.advance(dt, now);
        }
        for glass in self.panel_glass.values_mut() {
            glass.advance(dt, now);
        }
        self.bar_glass.advance(dt, now);
        self.chrome_glass.advance(dt, now);
        for surface in self
            .built
            .values_mut()
            .flat_map(|built| &mut built.surfaces)
        {
            surface.live = self.growing.get(&surface.key).is_some_and(Growing::is_live);
        }
        self.stretch.advance(dt, now);
        self.strip.advance(dt, now);
        if let Some(menu) = &mut self.menu {
            menu.advance(dt, now);
        }
        if self.menu.as_ref().is_some_and(Menu::is_gone) {
            self.menu = None;
        }
        self.carry.advance(dt, now);
        self.bubble.advance(dt, now);
        if self.stage.clearing
            && self.stage.morph.w.value() < 1.0
            && self.stage.morph.h.value() < 1.0
            && self.stage.morph.layers[COLLAPSED_LAYER].value() <= 0.005
            && self.bubble.is_empty()
        {
            self.stage.clearing = false;
            self.stage.morph.w.reset(0.0);
            self.stage.morph.h.reset(0.0);
            self.cache.clear();
            self.dirty = true;
        }
        laps.lap("step");
        self.measure_locals(painter);
        self.forget_unsettled();
        laps.lap("measure");
        self.refresh_panel(glyphs, painter, gpu);
        if std::mem::take(&mut self.reenter)
            && let Some(at) = self.pointer.filter(|&at| !self.bubble.covers(at))
        {
            self.entered = None;
            self.enter(at);
        }
        laps.lap("layout");
        let soon = now + self.on_beat(TICK);
        self.cache
            .retain(|_, cached| !(cached.moving && cached.redraw_at.is_some_and(|at| at <= soon)));
        self.draw_missing(glyphs, painter, gpu, now);
        laps.lap("widgets");
        self.sync_menu_icons();
        self.sync_droplets();
        self.retarget();
        if self.stage.mode == Mode::Collapsed
            && !self.stage.hidden()
            && !self.stage.fullscreen
            && !self.stage.held.is_settled()
        {
            let width = collapsed_width(self.bar_width(false), self.stage.hovered);
            self.stage.morph.w.reset(width);
        }
        self.stand.aim(
            self.stage.stance(),
            self.stage.morph.h.target(),
            self.look.top,
            now,
        );
        laps.lap("aim");
        let mut sprites = self.compose(glyphs, painter, gpu);
        let radius = self.look.corner.0.min(self.body[3] / 2.0);
        self.stand
            .dress(&mut sprites, self.body, radius, self.scale, self.shown_at);
        laps.lap("compose");
        self.sync_regions(compositor);
        let moved = self.sync_layer();
        laps.lap("regions");
        if !self.show(&sprites, gpu, now) && moved {
            self.layer().commit();
        }
        laps.lap("present");
        if let Some(total) = laps.over(SLOW_FRAME) {
            debug!(
                target: "island::frames",
                mode = ?self.stage.mode,
                total = ?total,
                sprites = sprites.len(),
                stages = %laps,
                "slow frame"
            );
        }
        self.frame = sprites;
        self.drew_at = now;
        let open = self.stage.mode != Mode::Collapsed;
        let morph = &self.stage.morph;
        let active = self.stage.active_layer();
        self.built.retain(|layer, _| {
            Some(*layer) == active
                || morph.layers[*layer].value() > 0.001
                || !morph.slides[*layer].is_settled()
        });
        let built = &self.built;
        self.eases.retain(|layer, _| built.contains_key(layer));
        self.panel_glass
            .retain(|layer, _| built.contains_key(layer));
        self.layouts.retain(|layer, _| built.contains_key(layer));
        self.growing.retain(|key, growing| {
            !growing.is_settled()
                || built
                    .values()
                    .any(|built| built.surfaces.iter().any(|surface| surface.key == *key))
        });
        self.rises.retain(|layer, _| built.contains_key(layer));
        self.texts.retain(|layer, _| built.contains_key(layer));
        let settled = self.still(|local| local.is_settled());
        tracing::trace!(
            target: "island::frames",
            settled,
            beaming = self.beaming,
            aura = self.aura.is_lit(),
            unsettled = ?self
                .stage
                .locals
                .iter()
                .filter(|(_, local)| !local.is_settled())
                .map(|(name, _)| *name)
                .collect::<Vec<_>>(),
            "frame done"
        );
        self.pace = None;
        if settled {
            self.stage.finish_closing();
            if let Some((frames, started)) = self.frames.take() {
                debug!(
                    target: "island::frames",
                    mode = ?self.stage.mode,
                    frames,
                    took = ?started.elapsed(),
                    "animation settled"
                );
            }
            self.last_frame = None;
            // Charts slide with the clock, and countdowns run out.
            let moving = self.built.values().any(|built| {
                built
                    .charts
                    .iter()
                    .any(|chart| chart.phase.is_some_and(|phase| phase.now() < 1.0))
                    || !built.countdowns.is_empty()
            });
            let gliding = self.built.values().any(|built| {
                built.marquees.iter().any(|marquee| marquee.hover.is_none())
                    || !built.carets.is_empty()
                    || !built.pulses.is_empty()
                    || !built.pulsing.is_empty()
            });
            self.pace = open
                .then(|| {
                    if gliding {
                        Some(BRISK)
                    } else {
                        moving.then_some(TICK)
                    }
                })
                .flatten();
        } else {
            let (frames, _) = self.frames.get_or_insert((0, now));
            *frames += 1;
            self.last_frame = Some(now);
            self.pace = self.feature_pace();
            if self.pace.is_none() {
                self.dirty = true;
            }
        }
        let soonest = [
            self.beaming.then_some(self.frame_time),
            (self.aura.is_lit()
                && !self.stage.hidden()
                && !self.stage.perching()
                && self.stage.morph.layers[COLLAPSED_LAYER].value() > 0.001)
                .then_some(TICK),
        ]
        .into_iter()
        .flatten()
        .min();
        if !self.dirty
            && let Some(soonest) = soonest
        {
            self.pace = Some(self.pace.map_or(soonest, |pace| pace.min(soonest)));
        }
        self.pace = self.pace.map(|pace| self.on_beat(pace));
        tracing::trace!(target: "island::frames", pace = ?self.pace, dirty = self.dirty, "paced");
    }

    /// Puts `sprites` on the surface, or sets up trying again; whether it went out.
    #[tracing::instrument(level = "trace", skip_all)]
    fn show(&mut self, sprites: &[Sprite], gpu: &Gpu, now: Instant) -> bool {
        let Some(surface) = self.window.drawing() else {
            return false;
        };
        let view = View {
            chain: self.chain,
            ..self.stand.view(self.scale)
        };
        match gpu.draw_in(surface, sprites, self.scale, view, &mut self.damage) {
            Presented::Shown => {
                tracing::trace!(
                    target: "island::frames",
                    display = ?self.stage.display,
                    surface = self.window.surface().id().protocol_id(),
                    "shown"
                );
                return true;
            }
            Presented::Skipped => {}
            Presented::Outdated => {
                let (w, h) = self.buffer_size();
                gpu.configure(surface, w, h);
            }
            Presented::Lost => self.window.clear_window(),
        }
        self.turn.missed(now);
        false
    }

    /// Goes beneath fullscreen windows once nothing of it shows there, so the compositor can put
    /// the window straight on the screen, and back over everything with the frame that shows
    /// something again.
    fn sync_layer(&mut self) -> bool {
        let sunk = self.stage.sunk();
        if sunk == self.sunk {
            return false;
        }
        self.sunk = sunk;
        self.layer()
            .set_layer(if sunk { Layer::Top } else { Layer::Overlay });
        tracing::debug!(target: "island::frames", sunk, "layer changed");
        true
    }

    #[tracing::instrument(level = "trace", skip_all)]
    fn sync_regions(&mut self, compositor: &CompositorState) {
        let (radius, power) = self.look.corner;
        let corner = (radius.min(self.body[3] / 2.0), power);
        let (holes, rows) = self
            .stand
            .regions(self.body, corner, self.scale)
            .unwrap_or_else(|| {
                let dripping = self.drip_shape[2] > 0.01;
                let rows = if self.merge.is_some() || !self.splits.is_empty() || dripping {
                    let merge = self.merge.unwrap_or_default();
                    crate::merge::rows(self.body, corner, merge, &self.splits, self.drip_shape)
                } else {
                    crate::merge::region(crate::merge::pixels_within(self.body), self.look.corner)
                };
                let (x, y) = self.stand.shift(self.scale);
                let (x, y) = (x.round() as i32, y.round() as i32);
                let on_surface = |[left, top, w, h]: [i32; 4]| [left + x, top + y, w, h];
                (
                    self.holes().into_iter().map(on_surface).collect(),
                    rows.into_iter().map(on_surface).collect(),
                )
            });
        // Both go into the key: over a fullscreen window the input stays empty while the blur
        // follows the island closing until it has mostly faded.
        let rows = if self.stage.fading()
            && self.stage.morph.layers[COLLAPSED_LAYER].value() < BLUR_GONE
        {
            Vec::new()
        } else {
            rows
        };
        let mut key = holes.clone();
        key.push([-1; 4]);
        key.extend(rows.iter().copied());
        if self.region.as_ref() == Some(&key) {
            return;
        }
        self.region = Some(key);
        let Ok(region) = Region::new(compositor) else {
            self.region = None;
            return;
        };
        for [x, y, w, h] in &holes {
            region.add(*x, *y, *w, *h);
        }
        self.window
            .surface()
            .set_input_region(Some(region.wl_region()));
        tracing::trace!(
            target: "island::frames",
            rows = rows.len(),
            holes = holes.len(),
            "regions sent"
        );
        #[cfg(feature = "tracy")]
        let blur = self.blur.as_ref().filter(|_| !crate::tracy::no_blur());
        #[cfg(not(feature = "tracy"))]
        let blur = self.blur.as_ref();
        if let Some(effect) = blur
            && let Ok(blur) = Region::new(compositor)
        {
            for [x, y, w, h] in rows {
                blur.add(x, y, w, h);
            }
            effect.set_blur_region(Some(blur.wl_region()));
        }
    }

    fn in_panel(&self, at: (f32, f32)) -> (f32, f32) {
        (at.0 - self.panel_at.0, at.1 - self.panel_at.1)
    }

    /// A press, in a panel or out of one, is held on what the pointer is still on.
    fn holding(&self, panel: bool) -> bool {
        let (Some(pressed), Some(at)) = (&self.pressed, self.pointer) else {
            return false;
        };
        let spot = if panel { self.in_panel(at) } else { at };
        pressed.panel == panel && inside(pressed.rect, spot)
    }

    /// The innermost area under `pointer` that `answer` finds something in.
    fn answer_at<T>(&self, pointer: (f32, f32), answer: impl Fn(&Hit) -> Option<T>) -> Option<T> {
        self.placed.iter().rev().find_map(|placed| {
            let hit = self
                .cache
                .get(&placed.widget)?
                .drawn
                .hits
                .get(placed.index)?;
            inside([placed.x, placed.y, placed.w, WIDGET_H], pointer)
                .then(|| answer(hit))
                .flatten()
        })
    }

    /// The pointer came over the island or left it. What features do with that, such as pausing a
    /// countdown, shows at once.
    fn hover(&mut self, over: bool) {
        if self.stage.hovered == over {
            return;
        }
        for name in self.stage.set_pointer(over) {
            self.note_change(name);
        }
        self.dirty = true;
    }

    /// `at` is on its surface, which shows the island moved while it stands off the bar.
    pub fn pointer_moved(&mut self, at: (f32, f32)) {
        let (x, y) = self.stand.shift(self.scale);
        let at = (at.0 - x, at.1 - y);
        self.pointer = Some(at);
        let on_bubble = self.bubble.covers(at);
        self.point(if on_bubble { None } else { Some(at) });
        if on_bubble {
            self.hover(false);
            self.aim_menu_leave(None);
            self.tip = None;
            self.leave_at = None;
            self.last_frame.get_or_insert_with(Instant::now);
            self.dirty = true;
            return;
        }
        self.hover(true);
        self.leave_at = None;
        self.aim_menu_leave(Some(at));
        if let Some(grip) = self.held.clone() {
            let x = at.0 - self.panel_at.0 - grip.rect[0] - grip.offset;
            let width = grip.rect[2].max(1.0);
            let over = if x < 0.0 { x } else { (x - width).max(0.0) };
            self.stretch.reset(rubber(over, STRETCH_REACH));
            self.pulled = Some(grip.key);
            (grip.on_change)((x / width).clamp(0.0, 1.0), &mut IslandUi { island: self });
            self.dirty = true;
        }
        self.enter(at);
        let (tip, charted) = self.tip_at(at);
        match (&mut self.tip, tip) {
            (Some(shown), Some(text)) if shown.text == text => shown.at = at,
            (Some(shown), Some(text)) if shown.charted && charted => {
                shown.text = text;
                shown.at = at;
            }
            (_, Some(text)) => {
                let now = Instant::now();
                self.tip = Some(Tip {
                    text,
                    since: now,
                    at,
                    charted,
                    rechecked: now,
                });
            }
            (_, None) => self.tip = None,
        }
        self.dirty = true;
    }

    /// A menu that closes as the pointer leaves it, and the widget it hangs from, does so a
    /// moment after the pointer is off both; coming back keeps it open.
    fn aim_menu_leave(&mut self, at: Option<(f32, f32)>) {
        let leaves = self
            .menu
            .as_ref()
            .is_some_and(|menu| menu.leaves && menu.is_open());
        let Some((home, _)) = self.menu_home.filter(|_| leaves) else {
            self.menu_leave_at = None;
            return;
        };
        let body = self.body;
        let over = at.is_some_and(|at| {
            self.menu.as_ref().is_some_and(|menu| inside(menu.rect, at))
                || self.placed.iter().any(|placed| {
                    placed.widget == home && inside([placed.x, body[1], placed.w, body[3]], at)
                })
        });
        if over {
            self.menu_leave_at = None;
        } else if self.menu_leave_at.is_none() {
            self.menu_leave_at = Some(Instant::now() + LEAVE_GRACE);
        }
    }

    /// Tells the row under `at` the pointer came onto it, once per row.
    fn enter(&mut self, at: (f32, f32)) {
        let entered = self.active_built().and_then(|built| {
            let local = self.in_panel(at);
            built
                .answering(local, |hit| hit.on_hover.is_some())
                .map(|hit| (hit.rect, hit.on_hover.clone()))
        });
        match entered {
            Some((rect, Some(handler))) if self.entered != Some(rect) => {
                self.entered = Some(rect);
                handler(&mut IslandUi { island: self });
            }
            Some(_) => {}
            None => self.entered = None,
        }
    }

    fn point(&mut self, at: Option<(f32, f32)>) {
        let local = at.map(|at| self.in_panel(at));
        let told = self.active_built().and_then(|built| {
            built.hits.iter().find_map(|hit| {
                let handler = hit.on_point.clone()?;
                let [x, y, w, h] = hit.rect;
                let from = local.map(|(px, py)| {
                    (
                        (px - x - w / 2.0) / w.max(1.0),
                        (py - y - h / 2.0) / h.max(1.0),
                    )
                });
                Some((handler, from))
            })
        });
        let Some((handler, from)) = told.filter(|_| local.is_some() || self.pointed) else {
            self.pointed = false;
            return;
        };
        self.pointed = local.is_some();
        handler(from, &mut IslandUi { island: self });
    }

    /// What the chart under `at` says there.
    fn chart_reading(&self, at: (f32, f32)) -> Option<SharedString> {
        let local = self.in_panel(at);
        let chart = self
            .active_built()?
            .charts
            .iter()
            .find(|chart| inside(chart.rect, local))?;
        let across = (local.0 - chart.rect[0]) / chart.rect[2].max(1.0);
        let phase = chart.phase.map_or(1.0, Phase::now).clamp(0.0, 1.0);
        let words = chart::text(&chart.series, card::SLOTS, phase, across);
        (!words.is_empty()).then(|| words.into())
    }

    /// The tooltip of whatever is at `at`, and whether it reads off a chart.
    fn tip_at(&self, at: (f32, f32)) -> (Option<Tooltip>, bool) {
        let chrome = self
            .chrome
            .iter()
            .find(|hit| inside(hit.rect, at) && !hit.tip.is_empty())
            .map(|hit| Tooltip::text(hit.tip));
        let panel = self.active_built().and_then(|built| {
            let local = self.in_panel(at);
            built
                .answering(local, |hit| hit.tip.is_some())
                .and_then(|hit| hit.tip.clone())
                .map(Tooltip::Text)
        });
        let read = self.chart_reading(at).map(Tooltip::Text);
        let charted = chrome.is_none() && panel.is_none() && read.is_some();
        let icon = self
            .menu
            .as_ref()
            .filter(|menu| menu.is_open())
            .and_then(|menu| menu.tip_at(at))
            .map(Tooltip::text);
        let tip = chrome
            .or(panel)
            .or(icon)
            .or(read)
            .or_else(|| self.answer_at(at, |hit| hit.tip.clone()));
        (tip, charted)
    }

    /// A shown tooltip keeps up with what it is for, as a widget's value or a chart changes.
    fn retip(&mut self) {
        let Some(tip) = &mut self.tip else {
            return;
        };
        if tip.rechecked.elapsed() < RETIP_EVERY {
            return;
        }
        tip.rechecked = Instant::now();
        let at = tip.at;
        if let (Some(text), charted) = self.tip_at(at)
            && let Some(tip) = &mut self.tip
            && tip.text != text
        {
            tip.text = text;
            tip.charted = charted;
        }
    }

    fn active_built(&self) -> Option<&Built> {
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

    fn reaching(&self, now: Instant) -> bool {
        self.reach_until.is_some_and(|until| until > now)
    }

    /// Where the pointer reaches it, for covers to leave open.
    pub fn holes(&self) -> Vec<[i32; 4]> {
        let body = self.body.map(|value| value.round() as i32);
        let (x, y) = self.panel_at;
        let reaches = self.active_built().into_iter().flat_map(|built| {
            built.reaches.iter().map(move |[left, top, w, h]| {
                [left + x, top + y, *w, *h].map(|value| value.round() as i32)
            })
        });
        let perching = self.stage.perching() && !self.reaching(Instant::now());
        let bubble = self
            .bubble
            .rects()
            .into_iter()
            .filter(|_| !perching)
            .map(|rect| rect.map(|value| value.round() as i32));
        // Over a fullscreen window the pointer passes through what is kept there to the window.
        std::iter::once(body)
            .filter(|_| !self.stage.hidden() && !perching)
            .chain(
                self.menu
                    .as_ref()
                    .map(|menu| menu.rect.map(|value| value.round() as i32)),
            )
            .chain(reaches)
            .chain(bubble)
            .collect()
    }

    /// Holds off the screen going idle while `awake`.
    pub fn keep_awake(
        &mut self,
        awake: bool,
        manager: &ZwpIdleInhibitManagerV1,
        handle: &QueueHandle<EffectState>,
    ) {
        if awake == self.inhibitor.is_some() {
            return;
        }
        match self.inhibitor.take() {
            Some(inhibitor) => inhibitor.destroy(),
            None => {
                self.inhibitor = Some(manager.create_inhibitor(self.window.surface(), handle, ()));
            }
        }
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

    pub fn key(&mut self, key: &Key) {
        let Mode::Open(Panel::Feature(name)) = self.stage.mode else {
            return;
        };
        let features = self.stage.features.clone();
        let Some(feature) = features.get(name) else {
            return;
        };
        let mut outcome = Outcome::Close;
        self.stage
            .update_local(name, |local| outcome = feature.key(local, key));
        self.keyed(name, outcome);
    }

    /// Tells the open panel taking the keyboard that `modifier` came up.
    pub fn released(&mut self, modifier: Modifier) {
        let Mode::Open(Panel::Feature(name)) = self.stage.mode else {
            return;
        };
        let features = self.stage.features.clone();
        let Some(feature) = features.get(name) else {
            return;
        };
        let mut outcome = Outcome::Open;
        self.stage
            .update_local(name, |local| outcome = feature.released(local, modifier));
        self.keyed(name, outcome);
    }

    fn keyed(&mut self, name: &'static str, outcome: Outcome) {
        match outcome {
            Outcome::Open => self.local_changed(name),
            Outcome::Close => self.set_mode(Mode::Collapsed),
        }
    }

    /// What the pointer should look like over the island.
    pub fn cursor(&self) -> Cursor {
        if self.held.is_some() {
            return Cursor::Grabbing;
        }
        let Some(at) = self.pointer else {
            return Cursor::Default;
        };
        if self.bubble.covers(at) {
            let carried = self
                .bubble
                .carried_hit(&self.carried, at)
                .is_some_and(|(hit, _)| hit.on_click.is_some());
            return if carried {
                Cursor::Pointer
            } else {
                Cursor::Default
            };
        }
        if self
            .menu
            .as_ref()
            .is_some_and(|menu| menu.action_at(at).is_some())
            || self.chrome.iter().any(|hit| inside(hit.rect, at))
        {
            return Cursor::Pointer;
        }
        let local = self.in_panel(at);
        if let Some(built) = self.active_built() {
            if built.sliding.iter().any(|track| inside(track.seen, local)) {
                return Cursor::Grab;
            }
            if let Some(hit) = built
                .under(local)
                .find(|hit| hit.on_click.is_some() || hit.hover.is_some() || hit.blocks)
            {
                return if hit.typing.is_some() {
                    Cursor::Text
                } else if hit.on_click.is_some() && !hit.blocks || hit.hover.is_some() {
                    Cursor::Pointer
                } else {
                    Cursor::Default
                };
            }
        }
        if self.stage.mode == Mode::Collapsed
            && self
                .answer_at(at, |hit| {
                    (hit.pressable || hit.on_click.is_some()).then_some(())
                })
                .is_some()
        {
            return Cursor::Pointer;
        }
        Cursor::Default
    }

    /// `button` as Linux numbers them.
    pub fn release(&mut self, button: u32) {
        if button == RIGHT {
            let local = self.pointer.map(|at| self.in_panel(at));
            let handler = self
                .active_built()
                .zip(local)
                .and_then(|(built, local)| built.under(local).find_map(|hit| hit.on_right.clone()));
            if let Some(handler) = handler {
                handler(&mut IslandUi { island: self });
                self.stale = true;
                self.dirty = true;
            }
            return;
        }
        self.held = None;
        self.stretch.retarget(0.0, SHAPE_SPRING);
        self.dirty = true;
        let Some(pressed) = self.pressed.take() else {
            return;
        };
        let Some(at) = self.pointer else {
            return;
        };
        let spot = if pressed.panel { self.in_panel(at) } else { at };
        if !inside(pressed.rect, spot) {
            return;
        }
        match pressed.act {
            Act::Chrome(Action::Open(panel)) => self.set_mode(Mode::Open(panel)),
            Act::Chrome(Action::Close) => self.set_mode(Mode::Collapsed),
            Act::Panel(handler) => {
                handler(&mut IslandUi { island: self });
                self.stale = true;
            }
            Act::Menu(action) => match action {
                menu::Action::Enter(index) => {
                    if let Some(menu) = &mut self.menu {
                        menu.enter(index);
                    }
                }
                menu::Action::Back => {
                    if let Some(menu) = &mut self.menu {
                        menu.back();
                    }
                }
                menu::Action::Pick(id) => {
                    if let Some(menu) = &self.menu {
                        (menu.pick)(id);
                    }
                    self.close_menu();
                }
                menu::Action::Icon(index) => {
                    let activate = self
                        .menu
                        .as_ref()
                        .and_then(|menu| menu.icon(index))
                        .map(|icon| icon.activate.clone());
                    match activate {
                        Some(Some(activate)) => {
                            activate();
                            self.close_menu();
                        }
                        Some(None) => self.choose_icon(index),
                        None => {}
                    }
                }
            },
            Act::Bar(press, x) => press(Pointer { x }, &mut IslandUi { island: self }),
        }
    }

    /// Names the pointer is on glide; off them they go back to their start.
    #[tracing::instrument(level = "trace", skip_all)]
    fn aim_glides(&mut self) {
        let local = self.pointer.map(|at| self.in_panel(at));
        let on: Vec<u64> = self
            .active_built()
            .into_iter()
            .flat_map(|built| &built.marquees)
            .filter(|marquee| {
                marquee
                    .hover
                    .is_some_and(|rect| local.is_some_and(|local| inside(rect, local)))
            })
            .map(|marquee| marquee.key)
            .collect();
        self.glides.retain(|key, _| on.contains(key));
        for key in on {
            self.glides.entry(key).or_insert_with(Instant::now);
        }
    }

    /// Sliders the pointer is on show a handle, a little bigger while held.
    #[tracing::instrument(level = "trace", skip_all)]
    fn aim_grips(&mut self) {
        let held = self.held.as_ref().map(|grip| grip.key);
        let local = self.pointer.map(|at| self.in_panel(at));
        let Some(built) = self.active_built() else {
            self.grips.clear();
            return;
        };
        let aims: Vec<(u64, f32)> = built
            .sliding
            .iter()
            .filter(|track| track.rect[3] <= HIT_H + 0.5)
            .map(|track| {
                let over = local.is_some_and(|local| inside(track.seen, local));
                let tall = if held == Some(track.key) {
                    HELD_H
                } else if over {
                    HOVER_H
                } else {
                    0.0
                };
                (track.key, tall)
            })
            .collect();
        self.grips
            .retain(|key, _| aims.iter().any(|(aimed, _)| aimed == key));
        for (key, tall) in aims {
            self.grips
                .entry(key)
                .or_insert_with(|| Spring::new(0.0, SHAPE_SPRING, 0.1))
                .retarget(tall, SHAPE_SPRING);
        }
    }

    pub fn pointer_left(&mut self) {
        self.point(None);
        self.pointer = None;
        self.pressed = None;
        self.tip = None;
        self.last_frame.get_or_insert_with(Instant::now);
        self.hover(false);
        self.aim_menu_leave(None);
        let stays = matches!(self.stage.mode, Mode::Open(Panel::Feature(name)) if features::stays_open(name));
        if !stays && !matches!(self.stage.mode, Mode::Collapsed | Mode::Open(Panel::Popups)) {
            self.leave_at = Some(Instant::now() + LEAVE_GRACE);
        }
        self.dirty = true;
    }

    /// `button` as Linux numbers them.
    pub fn press(&mut self, button: u32) {
        let Some(at) = self.pointer else {
            return;
        };
        self.tip = None;
        if self.bubble.covers(at) {
            let carried = self
                .bubble
                .carried_hit(&self.carried, at)
                .and_then(|(hit, rect)| bar_press(hit, button).map(|press| (press, rect)));
            if let Some((press, rect)) = carried {
                if button == LEFT {
                    self.pressed = Some(Pressed {
                        act: Act::Bar(press, at.0),
                        rect,
                        panel: false,
                        sprites: (0, 0),
                    });
                } else {
                    press(Pointer { x: at.0 }, &mut IslandUi { island: self });
                }
                self.dirty = true;
            }
            return;
        }
        let menu_open = self.menu.as_ref().is_some_and(Menu::is_open);
        self.stopped = false;
        if menu_open {
            let row = self.menu.as_ref().and_then(|menu| menu.action_at(at));
            if let Some((_, menu::Action::Icon(index))) = row
                && button == RIGHT
            {
                self.choose_icon(index);
                return;
            }
            if let Some((rect, action)) = row.filter(|_| button == LEFT) {
                self.pressed = Some(Pressed {
                    act: Act::Menu(action),
                    rect,
                    panel: false,
                    sprites: (0, 0),
                });
                self.dirty = true;
                return;
            }
            if self.menu.as_ref().is_some_and(|menu| inside(menu.rect, at)) {
                return;
            }
            let holds = button == LEFT
                && self
                    .answer_at(at, |hit| hit.holds_press.then_some(()))
                    .is_some();
            if button == LEFT && !holds {
                self.close_menu();
            }
        }
        if button == LEFT
            && let Some(hit) = self.chrome.iter().find(|hit| inside(hit.rect, at))
        {
            self.pressed = Some(Pressed {
                act: Act::Chrome(hit.action),
                rect: hit.rect,
                panel: false,
                sprites: (0, 0),
            });
            return;
        }
        if let Some(built) = self.active_built() {
            let local = self.in_panel(at);
            let track = built
                .sliding
                .iter()
                .rev()
                .find(|track| button == LEFT && inside(track.seen, local))
                .map(|track| {
                    let level = track.fill.map_or(0.0, |(_, value)| value);
                    (track.key, track.rect, track.on_change.clone(), level)
                });
            if let Some((key, rect, on_change, level)) = track {
                let width = rect[2].max(1.0);
                let from_end = local.0 - (rect[0] + width * level);
                let on_end = from_end.abs() <= HANDLE_W;
                self.held = Some(Grip {
                    key,
                    rect,
                    on_change: on_change.clone(),
                    offset: if on_end { from_end } else { 0.0 },
                });
                if !on_end {
                    let value = ((local.0 - rect[0]) / width).clamp(0.0, 1.0);
                    on_change(value, &mut IslandUi { island: self });
                }
                self.dirty = true;
                return;
            }
            let found = built.under(local).find_map(|hit| {
                let handler = match button {
                    LEFT => hit.on_click.clone(),
                    RIGHT => hit.on_right.clone(),
                    _ => None,
                };
                handler.map(|handler| (handler, hit.rect, hit.immediate, (hit.from, hit.to)))
            });
            if let Some((handler, rect, immediate, sprites)) = found {
                if button == RIGHT {
                    return;
                }
                if immediate {
                    handler(&mut IslandUi { island: self });
                    self.stale = true;
                } else {
                    self.pressed = Some(Pressed {
                        act: Act::Panel(handler),
                        rect,
                        panel: true,
                        sprites,
                    });
                }
                self.dirty = true;
                return;
            }
        }
        let press = self.answer_at(at, |hit| bar_press(hit, button));
        self.pressing = self.placed.iter().rev().find_map(|placed| {
            let hit = self
                .cache
                .get(&placed.widget)?
                .drawn
                .hits
                .get(placed.index)?;
            (inside([placed.x, placed.y, placed.w, WIDGET_H], at)
                && bar_press(hit, button).is_some())
            .then_some((placed.widget, placed.index))
        });
        if let Some(press) = press {
            let place = self
                .placed
                .iter()
                .rev()
                .find(|placed| inside([placed.x, placed.y, placed.w, WIDGET_H], at))
                .map(|placed| [placed.x, placed.y, placed.w, WIDGET_H]);
            match place.filter(|_| button == LEFT) {
                Some(rect) => {
                    self.pressed = Some(Pressed {
                        act: Act::Bar(press, at.0),
                        rect,
                        panel: false,
                        sprites: (0, 0),
                    });
                }
                None => press(Pointer { x: at.0 }, &mut IslandUi { island: self }),
            }
        }
        if menu_open && button != LEFT && !self.stopped {
            self.close_menu();
        }
        self.dirty = true;
    }

    /// `touch` is a touchpad, which pulls past the ends; a wheel stops at them.
    pub fn scroll(&mut self, delta: f32, touch: bool) {
        let Some(at) = self.pointer else {
            return;
        };
        let local = self.in_panel(at);
        let rows = self
            .active_built()
            .and_then(|built| built.under(local).find_map(|hit| hit.on_rows.clone()));
        if let Some(rows) = rows {
            let per_notch = if touch {
                PIXELS_PER_NOTCH / ROW_PIXELS
            } else {
                LINES_PER_NOTCH
            };
            let total = self.rows_scrolled - delta * per_notch;
            let moved = total.trunc();
            self.rows_scrolled = total - moved;
            if moved != 0.0 {
                rows(moved as i32, &mut IslandUi { island: self });
                self.reenter = true;
            }
            return;
        }
        let area = self.active_built().and_then(|built| {
            built
                .scrolling
                .iter()
                .rev()
                .find(|area| {
                    let [left, top, right, bottom] = area.seen;
                    inside([left, top, right - left, bottom - top], local)
                })
                .map(|area| (area.key.clone(), area.reach))
        });
        if let Some((key, reach)) = area {
            if touch && reach > 0.0 {
                let moved = delta * PIXELS_PER_NOTCH;
                let offset = self.offsets.entry(key.clone()).or_default();
                let over = self.overs.entry(key.clone()).or_insert_with(|| Over {
                    pull: 0.0,
                    last: None,
                    stretch: Spring::new(0.0, SHAPE_SPRING, 0.1),
                });
                let (mut pull, y) = settle(over.pull, moved - *offset, moved, reach);
                let showing = over.stretch.value();
                if over.pull == 0.0 && pull * showing > 0.0 {
                    pull += unrubber(showing, REACH);
                }
                over.pull = pull;
                if pull != 0.0 {
                    over.last = Some(Instant::now());
                }
                *offset = -y;
                self.rescrolled(&key);
                return;
            }
            let offset = self.offsets.entry(key.clone()).or_default();
            *offset = (*offset - delta * WHEEL_PIXELS).clamp(0.0, reach);
            self.rescrolled(&key);
            return;
        }
        let scroll = self.answer_at(at, |hit| hit.on_scroll.clone());
        if let Some(scroll) = scroll {
            scroll(delta, &mut IslandUi { island: self });
            return;
        }
        if self.stage.mode == Mode::Collapsed
            && inside(self.body, at)
            && let Some(Widget(name)) = self.stage.layout.rim
            && let Some(feature) = self.stage.features.get(name)
        {
            feature.rim_scrolled(delta);
        }
    }
}

struct IslandUi<'a> {
    island: &'a mut Island,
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
