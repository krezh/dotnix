use std::{
    any::Any,
    cell::Cell,
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use futures::channel::oneshot;
use smithay_client_toolkit::shell::wlr_layer::LayerSurface;
use wayland_protocols::{
    ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
    wp::{
        fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1,
        idle_inhibit::zv1::client::zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1,
        viewporter::client::wp_viewport::WpViewport,
    },
};

use super::{
    pieces::Kept,
    sizes::{DEFAULT_FRAME_TIME, RETIP_EVERY, TIP_DELAY},
};
use crate::{
    bar::TabStrip,
    bar_widget::Press,
    components::{aura::Aura, slider::OnChange},
    config::{Look, Widget},
    gpu::{
        beat::Beat,
        bubble::Bubble,
        carry::Carry,
        chrome::{self, Action},
        damage::Damage,
        flight::Flight,
        glass::Glass,
        menu::{self, Menu},
        node::Layouts,
        panel::{self, Built, Shown},
        renderer::{Chain, NO_CHAIN, Sprite, Window},
        stand::Stand,
        turn::Turn,
        widget::Drawn,
    },
    menu::MenuNode,
    merge::{Merge, Piece, Split},
    panel::{Handler, SharedString},
    spring::Spring,
    stage::{CONTENT_IN, Panel, SHAPE_SPRING, SURFACE_H, Stage, Wanted},
    tooltip::Tooltip,
};

pub(super) struct Cached {
    pub(super) drawn: Drawn,
    /// Drawn afresh at this time, or `None` until something changes.
    pub(super) redraw_at: Option<Instant>,
    /// Animating, so it can be redrawn early with any frame drawn anyway.
    pub(super) moving: bool,
}

pub(super) struct Over {
    /// How far past an end it is pulled, above 0 past the top.
    pub(super) pull: f32,
    pub(super) last: Option<Instant>,
    pub(super) stretch: Spring,
}

pub(super) enum Act {
    Chrome(Action),
    Panel(Handler),
    Bar(Press, f32),
    Menu(menu::Action),
}

/// Taken as a button went down; acts if the button comes up still on `rect`.
pub(super) struct Pressed {
    pub(super) act: Act,
    pub(super) rect: [f32; 4],
    /// `rect` is in the panel's own coordinates.
    pub(super) panel: bool,
    pub(super) sprites: (usize, usize),
}

pub(super) struct Growing {
    pub(super) grown: Spring,
    pub(super) revealed: Spring,
    pub(super) open: bool,
    /// Where what opens it is, followed smoothly, as it can change size when picked from.
    pub(super) left: Spring,
    pub(super) width: Spring,
}

impl Growing {
    pub(super) fn new() -> Self {
        Self {
            grown: Spring::new(0.0, SHAPE_SPRING, 0.001),
            revealed: Spring::new(0.0, CONTENT_IN, 0.002),
            open: false,
            left: Spring::new(0.0, SHAPE_SPRING, 0.1),
            width: Spring::new(0.0, SHAPE_SPRING, 0.1),
        }
    }

    /// Whether its rows have grown far enough to answer the pointer.
    pub(super) fn is_live(&self) -> bool {
        self.open && self.grown.value().clamp(0.0, 1.0) >= crate::components::popover::ROWS_AT
    }

    pub(super) fn is_settled(&self) -> bool {
        self.grown.is_settled()
            && self.revealed.is_settled()
            && self.left.is_settled()
            && self.width.is_settled()
    }
}

/// A slider held by the pointer.
#[derive(Clone)]
pub(super) struct Grip {
    pub(super) key: u64,
    pub(super) rect: [f32; 4],
    pub(super) on_change: OnChange,
    /// Where on its end it was taken.
    pub(super) offset: f32,
}

pub(super) struct Awaited {
    pub(super) source: String,
    pub(super) response: oneshot::Receiver<Option<MenuNode>>,
    pub(super) anchor: f32,
    pub(super) pick: Box<dyn Fn(i32)>,
    /// The bar hit that asked for it.
    pub(super) home: Option<(Widget, usize)>,
}

pub(super) struct Tip {
    pub(super) text: Tooltip,
    pub(super) since: Instant,
    pub(super) at: (f32, f32),
    /// Reads off a chart, so changes as the pointer and the chart move.
    pub(super) charted: bool,
    /// When what is under the pointer was last looked at again, for content changing beneath it.
    pub(super) rechecked: Instant,
    pub(super) behind: bool,
    pub(super) shown: bool,
}

impl Tip {
    pub(super) fn due(&self) -> Option<Instant> {
        if !self.shown {
            Some(self.since + TIP_DELAY)
        } else if self.behind {
            Some(self.rechecked + RETIP_EVERY)
        } else {
            None
        }
    }
}

/// What a hover on the bar covers:a set of widgets side by side, by its place, or one of a
/// widget's hits.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum BarPane {
    Set(usize),
    Hit(Widget, usize),
}

/// A drop of glass below a widget, as placed: its middle, radius and how softly it blends, then
/// what it carries.
pub(super) struct Dripped {
    pub(super) shape: [f32; 4],
    pub(super) picture: Option<crate::picture::Picture>,
    pub(super) side: f32,
    pub(super) opacity: f32,
}

/// A hit placed in the frame just composed.
pub(super) struct Placed {
    pub(super) widget: Widget,
    pub(super) index: usize,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
}

pub struct Island {
    pub(super) window: Window,
    pub(super) damage: Damage,
    pub stage: Stage,
    pub output: wayland_client::protocol::wl_output::WlOutput,
    /// The last frame's sprites, kept so each frame reuses the allocation.
    pub(super) frame: Vec<Sprite>,
    pub blur: Option<ExtBackgroundEffectSurfaceV1>,
    pub scale: f32,
    /// Keeps the compositor's fractional scale coming, while there is one.
    pub fractional: Option<(WpViewport, WpFractionalScaleV1)>,
    pub configured: bool,
    pub turn: Turn,
    pub dirty: bool,
    /// How tall its screen is, which no panel outgrows.
    pub(super) screen_h: f32,
    /// Where it stands on its screen, and how big its surface is.
    pub stand: Stand,
    pub(super) look: Look,
    pub(super) cache: HashMap<Widget, Cached>,
    /// Each widget that asked for a droplet, as last drawn there, and whether it still does; once
    /// it stops it stays drawn while its droplet melts back in.
    pub(super) carried: HashMap<Widget, (Drawn, bool)>,
    /// The droplets splitting off the bar, as the shader takes them.
    pub(super) chain: Chain,
    /// The same droplets, for the regions the compositor takes.
    pub(super) splits: Vec<Split>,
    /// The drop of glass below a widget drawn this frame, as the shader takes it.
    pub(super) drip_shape: [f32; 4],
    pub(super) last_frame: Option<Instant>,
    pub(super) started: Instant,
    /// Panels still to be laid out unseen, so their first opening has its text and icons made;
    /// `None` until listed.
    pub(super) warm: Option<Vec<Panel>>,
    pub(super) warmed_at: Option<Instant>,
    pub(super) pointer: Option<(f32, f32)>,
    pub(super) pointed: bool,
    pub(super) tip: Option<Tip>,
    pub(super) placed: Vec<Placed>,
    pub(super) body: [f32; 4],
    /// Where the last frame's sprites stop being glass and start being what is on it.
    pub(super) content: usize,
    /// Each widget in the bar this frame, and where.
    pub(super) row: Vec<(Widget, [f32; 4])>,
    pub(super) region: Option<Vec<[i32; 4]>>,
    /// Sitting beneath fullscreen windows, on the top layer, while nothing of it shows.
    pub(super) sunk: bool,
    pub(super) inhibitor: Option<ZwpIdleInhibitorV1>,
    pub(super) pace: Option<Duration>,
    pub(super) drew_at: Instant,
    /// When the frame being drawn will be shown, so what loops is placed for that moment.
    pub(super) shown_at: Instant,
    /// When features still moving were last drawn anew.
    pub(super) moved_at: Instant,
    pub(super) strip: TabStrip,
    /// Each panel on show, as it was last laid out.
    pub(super) built: HashMap<usize, Built>,
    /// Each layer's panel as last measured and laid out, so doing it again works out only what
    /// changed.
    pub(super) layouts: HashMap<usize, (Layouts, Layouts)>,
    /// Where everything easing in each built panel has got to.
    pub(super) eases: HashMap<usize, HashMap<u64, Spring>>,
    /// The hover in each built panel, by where what it covers was laid out.
    pub(super) panel_glass: HashMap<usize, Glass<u64>>,
    /// The hover on the bar's widgets.
    pub(super) bar_glass: Glass<BarPane>,
    /// The hover on a panel's tabs and close button.
    pub(super) chrome_glass: Glass<chrome::Pane>,
    /// Each busy widget's beam.
    pub(super) bar_beams: HashMap<Widget, panel::Beam>,
    /// Each busy thing's beam in a panel.
    pub(super) panel_beams: HashMap<u64, panel::Beam>,
    /// A beam showed in the last frame.
    pub(super) beaming: bool,
    pub(super) aura: Aura,
    pub(super) aura_room: Option<usize>,
    /// What to draw of the glow as last made, when, and over how wide and how tall an area: the
    /// bar, down to the bottom of the menu hanging from it.
    pub(super) aura_shown: Option<([f32; 4], Instant, [f32; 2])>,
    /// The menu hanging from the bar as last drawn, blended into it.
    pub(super) merge: Option<Merge>,
    /// The pop-ups standing on their own as last drawn, blended into each other and the bar.
    pub(super) glass: Vec<Piece>,
    /// What each of those holds.
    pub(super) pieces: HashMap<SharedString, Kept>,
    /// Those last asked for.
    pub(super) wanted: Vec<Wanted>,
    /// They were at rest when last painted.
    pub(super) pieces_rest: bool,
    /// The bar is as wide as what is on it at every moment, rather than on its way there.
    pub(super) in_step: bool,
    /// How far the island's corners are those of a piece rather than its own.
    pub(super) rounding: Spring,
    /// How far each dropdown or menu has grown from what opens it.
    pub(super) growing: HashMap<SharedString, Growing>,
    /// What was chosen on each dropdown when it last stood open.
    pub(super) chosen: HashMap<SharedString, Option<usize>>,
    /// Which collapsed fields have no room to open in place.
    pub(super) cramped: HashMap<SharedString, bool>,
    /// Rows scrolled that have not added up to a whole one.
    pub(super) rows_scrolled: f32,
    /// A handler asked that nothing under it hears of the press.
    pub(super) stopped: bool,
    /// How far each thing that scrolls is pulled past an end.
    pub(super) overs: HashMap<SharedString, Over>,
    /// Since when each name the pointer is on has been gliding.
    pub(super) glides: HashMap<u64, Instant>,
    /// What a button going down took, to act on when it comes up.
    pub(super) pressed: Option<Pressed>,
    /// How tall each slider's handle is.
    pub(super) grips: HashMap<u64, Spring>,
    /// How far the slider `pulled` is pulled past an end.
    pub(super) stretch: Spring,
    pub(super) pulled: Option<u64>,
    /// How far each thing coming into view or going has got.
    pub(super) rises: HashMap<usize, HashMap<u64, Spring>>,
    /// What each bar widget's text shows.
    pub(super) widget_texts: HashMap<Widget, HashMap<u64, Shown>>,
    /// What each built panel's text shows.
    pub(super) texts: HashMap<usize, HashMap<u64, Shown>>,
    /// Lay the panel out again before drawing it.
    pub(super) stale: bool,
    /// Features that changed while a panel was open, laying it out again only if it shows them.
    pub(super) changed: HashSet<&'static str>,
    pub(super) wheels: HashMap<SharedString, crate::spring::Wheel>,
    pub(super) offsets: HashMap<SharedString, f32>,
    /// Where each panel was scrolled to when it last closed, so it opens there again.
    pub(super) scrolled: HashMap<Panel, HashMap<SharedString, f32>>,
    pub(super) chrome: Vec<chrome::Hit>,
    pub(super) panel_at: (f32, f32),
    /// Held while a panel is open, so what it shows keeps being read.
    pub(super) panel_watch: Option<Box<dyn Any>>,
    /// Until when the droplets kept over a fullscreen window take the pointer, as while a key is
    /// held.
    pub(super) reach_until: Option<Instant>,
    /// Lay the open panel out again this often, for what moves without new state.
    pub(super) refresh: Option<Duration>,
    pub(super) refreshed: Instant,
    /// The slider the pointer holds.
    pub(super) held: Option<Grip>,
    /// The row last told the pointer came onto it.
    pub(super) entered: Option<[f32; 4]>,
    /// The rows scrolled under the pointer, so the one under it is told again once they are laid
    /// out.
    pub(super) reenter: bool,
    pub(super) leave_at: Option<Instant>,
    /// The parts that moved last frame, which show where they came to rest once more.
    pub(super) moving: Vec<&'static str>,
    /// When each countdown last changed.
    pub(super) countdowns: HashMap<SharedString, Instant>,
    pub(super) redraw: Cell<Option<Duration>>,
    pub(super) redraw_at: Option<Instant>,
    pub(super) menu: Option<Menu>,
    /// A menu on its way from the app.
    pub(super) awaited: Option<Awaited>,
    /// Since the island started moving, and when it did.
    pub(super) frames: Option<(u32, Instant)>,
    pub(super) bubble: Bubble,
    /// While a panel grows out of its droplet or shrinks back into it.
    pub(super) flight: Option<Flight>,
    /// The bar left behind meanwhile.
    pub(super) bar_behind: Option<[f32; 4]>,
    /// Pictures carried between the bar, a peek at what is folded and the menu's row of icons.
    pub(super) carry: Carry,
    /// The widget a menu of icons hangs from, and the hit in it the menu follows; the pointer
    /// leaving both closes it, at this time.
    pub(super) menu_home: Option<(Widget, usize)>,
    pub(super) menu_leave_at: Option<Instant>,
    /// The menu of one of the icons in the row, on its way from the app, by the icon's key.
    pub(super) awaited_icon: Option<(String, oneshot::Receiver<Option<MenuNode>>)>,
    /// The bar hit a button last went down on, which a menu it opens hangs from.
    pub(super) pressing: Option<(Widget, usize)>,
    /// The drop of glass below a widget as last placed, drawn with the glass of the next frame.
    pub(super) drip: Option<Dripped>,
    /// How long its monitor shows each frame.
    pub(super) frame_time: Duration,
    /// When the compositor last showed one of its frames.
    pub beat: Beat,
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
            glass: Vec::new(),
            pieces: HashMap::new(),
            wanted: Vec::new(),
            pieces_rest: false,
            in_step: false,
            rounding: Spring::new(0.0, SHAPE_SPRING, 0.001),
            growing: HashMap::new(),
            chosen: HashMap::new(),
            cramped: HashMap::new(),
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
            wheels: HashMap::new(),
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
            flight: None,
            bar_behind: None,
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
}
