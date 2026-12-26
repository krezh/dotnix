//! The wgpu frontend's Wayland connection and loop: outputs become islands, and whatever features,
//! the compositor and `island ctl` send is applied as it arrives.

use std::{
    pin::Pin,
    rc::Rc,
    sync::Arc,
    task::{Context, Poll, Waker},
    thread,
    time::{Duration, Instant},
};

use futures::channel::{
    mpsc::{UnboundedReceiver, UnboundedSender},
    oneshot,
};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData},
    delegate_registry,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers, RepeatInfo},
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
    },
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
};
use tracing::{error, info, warn};
use wayland_client::{
    Connection, Proxy, QueueHandle, delegate_noop,
    globals::{GlobalList, registry_queue_init},
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface},
};
use wayland_protocols::{
    ext::background_effect::v1::client::{
        ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1,
        ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
    },
    wp::{
        cursor_shape::v1::client::{
            wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1},
            wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
        },
        fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        idle_inhibit::zv1::client::{
            zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1,
            zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1,
        },
        presentation_time::client::wp_presentation::WpPresentation,
        viewporter::client::wp_viewporter::WpViewporter,
    },
};

use super::{
    blocks::SEARCH_ICON,
    cover::Cover,
    island::{Cursor, Island, PIXELS_PER_NOTCH},
    laps::Laps,
    node::SEMIBOLD,
    paint::Painter,
    renderer::Gpu,
    wayland::{KEY_PACE, Scales, Woken, drain, key_of, key_pace, refresh_rate, wait, wipe_event},
};
use uuid::Uuid;

use crate::{
    bar, before_sleep, compositor,
    config::{Config, Startup},
    control::{Asked, Control, Reply, Report, Row},
    features::{self, AnyFeature, AnyLocal, Arrivals, Features, Frontend},
    glyphs::Glyphs,
    icons,
    key::{Key, Modifier},
    logging,
    portrait::{self, Sitting},
    profile,
    reload::{self, Loaded},
    stage::{COLLAPSED_H, Grab, Mode, Panel, SURFACE_H, SURFACE_W, Stage, report},
    wm::Snapshot,
};

const SLOW_TURN: Duration = Duration::from_millis(4);
/// Acted on when let go: closing hands the keyboard to the window below, which would see them.
const ON_RELEASE: [&str; 2] = ["escape", "enter"];

pub struct EffectState;
delegate_noop!(EffectState: ignore ExtBackgroundEffectManagerV1);
delegate_noop!(EffectState: ignore ExtBackgroundEffectSurfaceV1);
delegate_noop!(EffectState: ignore ZwpIdleInhibitManagerV1);
delegate_noop!(EffectState: ignore ZwpIdleInhibitorV1);

/// A key held down, by its code as the shift held with it changes its name.
struct Repeat {
    code: u32,
    key: Key,
    at: Instant,
}

struct App {
    registry_state: RegistryState,
    output_state: OutputState,
    seat_state: SeatState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    conn: Connection,
    blur_manager: Option<ExtBackgroundEffectManagerV1>,
    blur_handle: QueueHandle<EffectState>,
    idle_manager: Option<ZwpIdleInhibitManagerV1>,
    scale_handle: QueueHandle<Scales>,
    viewporter: Option<WpViewporter>,
    fractional: Option<WpFractionalScaleManagerV1>,
    cursors: Option<WpCursorShapeManagerV1>,
    /// Sets the pointer's look.
    cursor: Option<WpCursorShapeDeviceV1>,
    /// The last time the pointer came onto something of ours, and how it looks.
    cursor_at: Option<(u32, Option<Cursor>)>,
    /// How long a key is held before it repeats, and how often then; `None` if keys do not repeat.
    key_repeat: Option<(Duration, Duration)>,
    gpu: Option<Gpu>,
    painter: Painter,
    islands: Vec<Island>,
    /// The scales rows' icons are made at ahead of being shown.
    icon_scales: Vec<f32>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    modifiers: Modifiers,
    /// The keyboard just came to us, so the next modifiers say what is held now, whatever was
    /// pressed before.
    modifiers_fresh: bool,
    /// A key held down, and when it next repeats.
    repeat: Option<Repeat>,
    /// A key that acts when let go.
    held: Option<Key>,
    covers: Vec<Cover>,
    /// Which island holds the keyboard or the clicks, and which.
    grabbed: Option<(wl_output::WlOutput, Grab)>,
    /// The surface the compositor gave the keyboard, such as an island clicked into.
    keyboard_on: Option<wl_surface::WlSurface>,
    glyphs: Glyphs,
    /// The glyphs being looked up, off the main thread.
    resolving: Option<oneshot::Receiver<Glyphs>>,
    features: Rc<Features>,
    /// What features started since the loop last looked send.
    started: Arrivals,
    config: Startup,
    loaded: Loaded,
    /// Held while the screen locks before sleep.
    before_sleep: Option<before_sleep::Guard>,
    workspaces: Option<Snapshot>,
    new_outputs: Vec<wl_output::WlOutput>,
    /// Names each feature that changed, while something follows what the bar shows.
    changes: UnboundedSender<&'static str>,
    followed: bool,
}

impl App {
    fn island_of(&mut self, surface: &wl_surface::WlSurface) -> Option<&mut Island> {
        self.islands
            .iter_mut()
            .find(|island| island.layer().wl_surface() == surface)
    }

    fn open(&mut self, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        let info = self.output_state.info(&output);
        let scale = info.as_ref().map_or(1, |info| info.scale_factor);
        let surface = self.compositor.create_surface(qh);
        let namespace = profile::namespace();
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Overlay,
            Some(namespace),
            Some(&output),
        );
        layer.set_anchor(Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_size(0, SURFACE_H as u32);
        layer.set_exclusive_zone((self.config.look.top + COLLAPSED_H) as i32);
        let stage = Stage::new(
            self.config.layout.clone(),
            self.features.clone(),
            self.workspaces.clone(),
        );
        let mut island = Island::new(stage, layer, output, scale as f32, self.config.look);
        let surface = island.layer().wl_surface().clone();
        match (&self.viewporter, &self.fractional) {
            (Some(viewporter), Some(fractional)) => {
                let viewport = viewporter.get_viewport(&surface, &self.scale_handle, ());
                viewport.set_destination(SURFACE_W as i32, SURFACE_H as i32);
                let preferred =
                    fractional.get_fractional_scale(&surface, &self.scale_handle, surface.clone());
                island.fractional = Some((viewport, preferred));
            }
            _ => surface.set_buffer_scale(scale),
        }
        if let Some(rate) = info.as_ref().and_then(refresh_rate) {
            island.set_refresh_rate(rate);
        }
        if let Some(name) = info.and_then(|info| info.name) {
            island.set_output_name(&name);
        }
        island.blur = self.blur_manager.as_ref().map(|manager| {
            manager.get_background_effect(island.layer().wl_surface(), &self.blur_handle, ())
        });
        island.layer().commit();
        info!("opened an island");
        self.islands.push(island);
    }

    fn start_drawing(&mut self, index: usize) {
        let island = &mut self.islands[index];
        let size = [SURFACE_W, SURFACE_H];
        let result = match &self.gpu {
            Some(gpu) => island.bind_surface(gpu),
            None => island.start_gpu(&self.conn, size).map(|gpu| {
                self.gpu = Some(gpu);
            }),
        };
        if let Err(error) = result {
            error!("{error}");
            island.turn.missed(Instant::now());
        }
    }

    /// The island holding the keyboard or the clicks.
    fn holder(&mut self) -> Option<&mut Island> {
        let (held, _) = self.grabbed.as_ref()?;
        self.islands
            .iter_mut()
            .find(|island| island.output == *held)
    }

    /// The island with something open, so `island ctl` acts on what is showing, or else the one
    /// on the focused monitor.
    fn target(&mut self) -> Option<&mut Island> {
        let focused = self
            .workspaces
            .as_ref()
            .and_then(Snapshot::focused)
            .map(|monitor| Uuid::new_v5(&Uuid::NAMESPACE_DNS, monitor.name.as_bytes()));
        let at = self
            .grabbed
            .as_ref()
            .and_then(|(held, _)| {
                self.islands
                    .iter()
                    .position(|island| island.output == *held)
            })
            .or_else(|| {
                self.islands.iter().position(
                    |island| matches!(island.stage.mode, Mode::Open(panel) if panel != Panel::Popups),
                )
            })
            .or_else(|| {
                let focused = focused?;
                self.islands
                    .iter()
                    .position(|island| island.stage.display == Some(focused))
            })
            .unwrap_or(0);
        self.islands.get_mut(at)
    }

    /// The island keys go to: the one holding the keyboard, or else the one it is on.
    fn keyed(&mut self) -> Option<&mut Island> {
        if self.grabbed.is_some() {
            return self.holder();
        }
        let focused = self.keyboard_on.clone();
        self.islands
            .iter_mut()
            .find(|island| Some(island.layer().wl_surface()) == focused.as_ref())
    }

    fn key(&mut self, key: &Key) {
        if let Some(island) = self.keyed() {
            island.key(key);
        }
    }

    /// Keeps the pointer's look to what it is over.
    #[tracing::instrument(level = "trace", skip_all)]
    fn sync_cursor(&mut self) {
        let Some((serial, shown)) = self.cursor_at else {
            return;
        };
        let wanted = self
            .islands
            .iter()
            .map(Island::cursor)
            .find(|cursor| *cursor != Cursor::Default)
            .unwrap_or(Cursor::Default);
        if shown == Some(wanted) {
            return;
        }
        if let Some(device) = &self.cursor {
            device.set_shape(
                serial,
                match wanted {
                    Cursor::Default => Shape::Default,
                    Cursor::Pointer => Shape::Pointer,
                    Cursor::Text => Shape::Text,
                    Cursor::Grab => Shape::Grab,
                    Cursor::Grabbing => Shape::Grabbing,
                },
            );
        }
        self.cursor_at = Some((serial, Some(wanted)));
    }

    #[tracing::instrument(level = "trace", skip_all)]
    fn sync_covers(&mut self, qh: &QueueHandle<Self>) {
        let held = self.grabbed.as_ref().map(|(held, _)| held.clone());
        let grabbing: Vec<(wl_output::WlOutput, Grab)> = self
            .islands
            .iter()
            .filter(|island| island.grab() != Grab::None)
            .map(|island| (island.output.clone(), island.grab()))
            .collect();
        let taken = grabbing
            .iter()
            .find(|(output, _)| Some(output) != held.as_ref())
            .or_else(|| grabbing.first())
            .cloned();
        if let (Some(held), Some((output, _))) = (&held, &taken)
            && held != output
            && let Some(island) = self
                .islands
                .iter_mut()
                .find(|island| island.output == *held)
        {
            island.dismiss();
        }
        if taken != self.grabbed {
            self.grabbed = taken.clone();
            self.covers.clear();
            if let Some((held, grab)) = &taken {
                let outputs: Vec<wl_output::WlOutput> = self
                    .islands
                    .iter()
                    .map(|island| island.output.clone())
                    .collect();
                for output in outputs {
                    let keys = *grab == Grab::Keyboard && output == *held;
                    self.cover(qh, output, keys);
                }
            }
        }
        let holes = self
            .holder()
            .map(|island| (island.output.clone(), island.holes()));
        if let Some((output, holes)) = holes {
            for cover in &mut self.covers {
                let own: &[[i32; 4]] = if cover.output == output { &holes } else { &[] };
                if cover.size.0 > 0 {
                    cover.take_pointer_around(own, &self.compositor);
                }
            }
        }
    }

    /// Gives each island the whole of its screen while it stands off the bar, keeping the room it
    /// keeps clear at the top, and its own room across the top again once it is back.
    #[tracing::instrument(level = "trace", skip_all)]
    fn sync_screens(&mut self) {
        for island in &mut self.islands {
            let height = self
                .output_state
                .info(&island.output)
                .and_then(|info| info.logical_size)
                .map(|(_, height)| height);
            if let Some(height) = height {
                island.set_screen_height(height as f32);
            }
            let wanted = island.stand.wants_screen();
            if wanted == island.stand.asked {
                continue;
            }
            if wanted {
                let Some(height) = height else {
                    continue;
                };
                island.layer().set_size(0, height.max(1) as u32);
            } else {
                island.layer().set_size(0, SURFACE_H as u32);
            }
            island.stand.asked = wanted;
            island.layer().commit();
        }
    }

    fn cover(&mut self, qh: &QueueHandle<Self>, output: wl_output::WlOutput, keys: bool) {
        let scale = self
            .output_state
            .info(&output)
            .map_or(1, |info| info.scale_factor);
        let surface = self.compositor.create_surface(qh);
        let name = if keys {
            "island-keyboard"
        } else {
            "island-catcher"
        };
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface,
            Layer::Overlay,
            Some(name),
            Some(&output),
        );
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(if keys {
            KeyboardInteractivity::Exclusive
        } else {
            KeyboardInteractivity::None
        });
        layer.wl_surface().set_buffer_scale(scale);
        layer.commit();
        self.covers.push(Cover::new(layer, output, scale));
    }

    fn open_panel(
        &mut self,
        name: &str,
        view: Option<&str>,
        toggle: bool,
    ) -> Result<Reply, String> {
        let Some(panel) = Panel::parse(name) else {
            return Err(format!("No panel named {name}"));
        };
        let island = self.target().ok_or("No island is showing")?;
        let open = island.open_panel(panel, view, toggle);
        Ok(report::opened(name, view, island.stage.output(), open).into())
    }

    /// Reads the config again and applies what can change while island runs; one that is wrong
    /// changes nothing.
    fn reload(&mut self) -> Result<Report, String> {
        let config = self.loaded.source.load()?;
        if let Some(level) = self.loaded.new_log_level(&config) {
            logging::configure(level).map_err(|error| format!("[log] level: {error}"))?;
        }
        self.apply(config);
        reload::tell(&[]);
        info!("config reloaded");
        Ok(report::reloaded())
    }

    /// Goes on with `config`, touching only what differs from the one in use.
    fn apply(&mut self, config: Config) {
        let changed = self.loaded.changed_features(&config);
        let before = std::mem::replace(&mut self.loaded.config, config);
        let config = &self.loaded.config;
        let theme = &config.appearance.icon_theme;
        let icons = *theme != before.appearance.icon_theme;
        if icons {
            icons::set_theme(theme);
        }
        if config.features.battery != before.features.battery {
            self.features
                .alert_batteries(config.features.battery.clone());
        }
        for name in &changed {
            if let Some(feature) = self.features.get(name) {
                feature.reload(config.features.settings.get(name));
            }
        }
        let relaid = config.bar != before.bar;
        self.config = Startup::new(config, self.config.look.top);
        if icons {
            self.resolve_glyphs();
            for feature in self.features.iter() {
                feature.icons_changed();
            }
        }
        self.sync_before_sleep();
        self.run_features();
        for island in &mut self.islands {
            if relaid {
                island.set_layout(self.config.layout.clone());
            }
            island.set_look(self.config.look);
        }
    }

    /// Starts the features the config needs that are not running yet and stops those it no longer
    /// needs.
    fn run_features(&mut self) {
        let layout = &self.config.layout;
        let fitted = features::fit(
            &self.features,
            |name| layout.shows(name),
            &self.loaded.config.features.settings,
        );
        if let Some((features, sent)) = fitted {
            self.features = Rc::new(features);
            self.started.extend(sent);
            for island in &mut self.islands {
                island.stage.run_with(self.features.clone());
            }
            self.features.changed();
        }
        for feature in self.features.iter() {
            self.measure_live(feature);
        }
    }

    fn measure_live(&self, feature: &dyn AnyFeature) {
        let glows = self.config.look.glow > 0.0 && feature.glow().is_some();
        let shown = || {
            feature
                .live_widgets()
                .iter()
                .any(|widget| self.config.layout.shows(widget) && feature.present(widget, None))
        };
        feature.want_live(glows || shown());
    }

    fn make_row_icons(&mut self, name: &str) {
        let Some(feature) = self.features.get(name) else {
            return;
        };
        let icons = feature.row_icons();
        for scale in &self.icon_scales {
            self.painter.make_ahead(&icons, SEARCH_ICON, *scale);
        }
    }

    fn sync_icon_scales(&mut self) {
        let mut scales: Vec<f32> = self.islands.iter().map(|island| island.scale).collect();
        scales.sort_by(f32::total_cmp);
        scales.dedup();
        if scales == self.icon_scales {
            return;
        }
        self.icon_scales = scales;
        let features = self.features.clone();
        for feature in features.iter() {
            self.make_row_icons(feature.name());
        }
    }

    fn sync_before_sleep(&mut self) {
        if !self.loaded.config.lock.before_sleep {
            self.before_sleep = None;
        } else if self.before_sleep.is_none() {
            self.before_sleep = before_sleep::start();
        }
    }

    fn resolve_glyphs(&mut self) {
        let (sender, resolved) = oneshot::channel();
        self.resolving = Some(resolved);
        thread::spawn(move || {
            let specs = [features::glyphs(), bar::GLYPHS.to_vec()].concat();
            let _ = sender.send(Glyphs::resolve(&specs));
        });
    }

    #[tracing::instrument(level = "trace", skip_all)]
    fn answer(&mut self, asked: Asked) {
        let Asked { control, answer } = asked;
        let reply: Result<Reply, String> = match control {
            Control::Open(name, view) => self.open_panel(&name, view.as_deref(), false),
            Control::Toggle(name, view) => self.open_panel(&name, view.as_deref(), true),
            Control::Close => {
                for island in &mut self.islands {
                    island.dismiss();
                }
                Ok(Report::did(Row::said("Closed what was open")).into())
            }
            Control::Reach(switch) => {
                let mut reaching = false;
                for island in &mut self.islands {
                    reaching |= island.reach(switch);
                }
                let said = if reaching {
                    "Droplets over fullscreen take the pointer"
                } else {
                    "Droplets over fullscreen let the pointer through"
                };
                Ok(Report::did(Row::said(said)).into())
            }
            Control::Feature(name, args) => self
                .features
                .get(name)
                .ok_or_else(|| format!("The {name} feature is not running"))
                .map(|feature| {
                    let args: Vec<&str> = args.iter().map(String::as_str).collect();
                    feature.command(&args)
                }),
            Control::Status => Ok(report::status(self.workspaces.as_ref(), &self.features).into()),
            Control::Reload => self.reload().map(Reply::from),
        };
        match reply {
            Ok(Reply::Now(report)) => {
                let _ = answer.send(Ok(report));
            }
            Ok(Reply::Later(report)) => {
                thread::spawn(move || {
                    let report = pollster::block_on(report)
                        .unwrap_or_else(|_| Err("island stopped before answering".to_owned()));
                    let _ = answer.send(report);
                });
            }
            Err(error) => {
                let _ = answer.send(Err(error));
            }
        }
    }

    /// Hands over how each bar looks now.
    fn sit(&mut self, sitting: Sitting) {
        self.followed = true;
        let windows = compositor::windows();
        let portraits = match &self.gpu {
            Some(gpu) => self
                .islands
                .iter_mut()
                .filter_map(|island| {
                    let mut portrait =
                        island.portrait(&self.glyphs, &mut self.painter, gpu, sitting.wanted)?;
                    let info = self.output_state.info(&island.output)?;
                    portrait.output = info.name?;
                    let monitors = self.workspaces.iter().flat_map(|all| &all.monitors);
                    if let Some(monitor) = monitors
                        .into_iter()
                        .find(|monitor| monitor.name == portrait.output)
                    {
                        portrait.focused = monitor.focused;
                        portrait.windows = portrait::showing(monitor, &windows);
                    }
                    Some(portrait)
                })
                .collect(),
            None => Vec::new(),
        };
        let _ = sitting.answer.send(portraits);
    }

    #[tracing::instrument(level = "trace", skip_all)]
    fn set_workspaces(&mut self, snapshot: Snapshot) {
        self.workspaces = Some(snapshot.clone());
        for island in &mut self.islands {
            island.set_workspaces(snapshot.clone());
        }
    }
}

impl Frontend for App {
    fn islands(&self) -> usize {
        self.islands.len()
    }

    fn local(&self, island: usize, name: &str) -> Option<&dyn AnyLocal> {
        self.islands.get(island)?.stage.local(name)
    }

    fn update_local(
        &mut self,
        island: usize,
        name: &'static str,
        action: &mut dyn FnMut(&mut dyn AnyLocal),
    ) {
        if let Some(island) = self.islands.get_mut(island) {
            island.stage.update_local(name, action);
            island.local_changed(name);
        }
    }

    fn changed(&mut self, name: &'static str) {
        self.features.changed();
        if let Some(feature) = self.features.get(name) {
            self.measure_live(feature);
        }
        self.make_row_icons(name);
        if self.followed {
            let _ = self.changes.unbounded_send(name);
        }
        for island in &mut self.islands {
            island.feature_changed(name);
        }
    }

    fn live(&mut self, name: &'static str) {
        for island in &mut self.islands {
            island.feature_live(name);
        }
    }

    fn panel_moved(&mut self, name: &'static str) {
        for island in &mut self.islands {
            island.panel_moved(name);
        }
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        scale: i32,
    ) {
        let gpu = self.gpu.as_ref();
        if let Some(island) = self
            .islands
            .iter_mut()
            .find(|island| island.layer().wl_surface() == surface)
            .filter(|island| island.fractional.is_none())
        {
            surface.set_buffer_scale(scale);
            island.set_scale(scale as f32, gpu);
            island.dirty = true;
        }
        if let Some(cover) = self
            .covers
            .iter_mut()
            .find(|cover| cover.layer().wl_surface() == surface)
        {
            cover.rescale(scale, gpu);
        }
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }

    fn frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        _: u32,
    ) {
        tracing::trace!(
            target: "island::frames",
            surface = surface.id().protocol_id(),
            "frame callback"
        );
        if let Some(island) = self.island_of(surface) {
            island.turn.answered();
        }
    }

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.new_outputs.push(output);
    }

    fn update_output(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        let Some(rate) = self
            .output_state
            .info(&output)
            .as_ref()
            .and_then(refresh_rate)
        else {
            return;
        };
        for island in self
            .islands
            .iter_mut()
            .filter(|island| island.output == output)
        {
            island.set_refresh_rate(rate);
        }
    }

    fn output_destroyed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        self.islands.retain(|island| island.output != output);
        self.new_outputs.retain(|new| *new != output);
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        self.islands.retain(|island| island.layer() != layer);
        self.covers.retain(|cover| cover.layer() != layer);
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        if let Some(island) = self
            .islands
            .iter_mut()
            .find(|island| island.layer() == layer)
        {
            island.configured = true;
            island.resized(configure.new_size, self.gpu.as_ref());
            island.dirty = true;
        }
        let holes = self
            .holder()
            .map(|island| (island.output.clone(), island.holes()));
        if let (Some(cover), Some(gpu)) = (
            self.covers.iter_mut().find(|cover| cover.layer() == layer),
            &self.gpu,
        ) {
            cover.size = configure.new_size;
            let own = holes
                .as_ref()
                .filter(|(output, _)| *output == cover.output)
                .map_or(&[][..], |(_, holes)| holes.as_slice());
            cover.take_pointer_around(own, &self.compositor);
            cover.init_surface(gpu);
            cover.draw(gpu);
        }
    }
}

impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer && self.pointer.is_none() {
            match self.seat_state.get_pointer(qh, &seat) {
                Ok(pointer) => {
                    self.cursor = self
                        .cursors
                        .as_ref()
                        .map(|manager| manager.get_pointer(&pointer, &self.scale_handle, ()));
                    self.pointer = Some(pointer);
                }
                Err(error) => warn!("no pointer: {error}"),
            }
        }
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            match self.seat_state.get_keyboard(qh, &seat, None) {
                Ok(keyboard) => self.keyboard = Some(keyboard),
                Err(error) => warn!("no keyboard: {error}"),
            }
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Pointer
            && let Some(pointer) = self.pointer.take()
        {
            if let Some(device) = self.cursor.take() {
                device.destroy();
            }
            self.cursor_at = None;
            pointer.release();
            self.islands.iter_mut().for_each(Island::pointer_left);
        }
        if capability == Capability::Keyboard
            && let Some(keyboard) = self.keyboard.take()
        {
            keyboard.release();
            self.repeat = None;
            self.held = None;
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for App {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            if let PointerEventKind::Enter { serial } = event.kind {
                self.cursor_at = Some((serial, None));
            }
            if self
                .covers
                .iter()
                .any(|cover| cover.layer().wl_surface() == &event.surface)
            {
                if matches!(event.kind, PointerEventKind::Press { .. })
                    && let Some(island) = self.holder()
                {
                    island.pressed_outside();
                }
                continue;
            }
            let Some(island) = self.island_of(&event.surface) else {
                continue;
            };
            let at = (event.position.0 as f32, event.position.1 as f32);
            match &event.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    island.pointer_moved(at);
                }
                PointerEventKind::Leave { .. } => island.pointer_left(),
                PointerEventKind::Press { button, .. } => island.press(*button),
                PointerEventKind::Release { button, .. } => island.release(*button),
                PointerEventKind::Axis {
                    vertical, source, ..
                } => {
                    let delta = if vertical.value120 != 0 {
                        vertical.value120 as f32 / 120.0
                    } else if vertical.discrete != 0 {
                        vertical.discrete as f32
                    } else {
                        vertical.absolute as f32 / PIXELS_PER_NOTCH
                    };
                    island.scroll(-delta, *source == Some(wl_pointer::AxisSource::Finger));
                }
            }
        }
    }
}

impl KeyboardHandler for App {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        surface: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
        self.keyboard_on = Some(surface.clone());
        self.modifiers_fresh = true;
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
    ) {
        self.keyboard_on = None;
        self.repeat = None;
        self.held = None;
    }

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        mut event: KeyEvent,
    ) {
        let key = key_of(&event, &self.modifiers);
        wipe_event(&mut event);
        if key.name.is_empty() {
            return;
        }
        if ON_RELEASE.contains(&key.name.as_str()) {
            self.held.get_or_insert(key);
            return;
        }
        self.key(&key);
        if let Some((after, _)) = self.key_repeat {
            self.repeat = Some(Repeat {
                code: event.raw_code,
                key,
                at: Instant::now() + after,
            });
        }
    }

    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        mut event: KeyEvent,
    ) {
        self.repeat.take_if(|repeat| repeat.code == event.raw_code);
        let released = key_of(&event, &self.modifiers);
        wipe_event(&mut event);
        if let Some(key) = self.held.take_if(|held| held.name == released.name) {
            self.key(&key);
        }
    }

    fn update_repeat_info(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        info: RepeatInfo,
    ) {
        self.key_repeat = key_pace(info);
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        let was = if self.modifiers_fresh {
            Modifiers {
                ctrl: true,
                shift: true,
                alt: true,
                logo: true,
                ..modifiers
            }
        } else {
            self.modifiers
        };
        self.modifiers_fresh = false;
        self.modifiers = modifiers;
        let released = [
            (was.ctrl && !modifiers.ctrl, Modifier::Control),
            (was.shift && !modifiers.shift, Modifier::Shift),
            (was.alt && !modifiers.alt, Modifier::Alt),
            (was.logo && !modifiers.logo, Modifier::Super),
        ];
        for (came_up, modifier) in released {
            if came_up && let Some(island) = self.keyed() {
                island.released(modifier);
            }
        }
    }
}

delegate_registry!(App);

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

smithay_client_toolkit::delegate_dispatch2!(App);

fn bind(
    globals: &GlobalList,
    handle: &QueueHandle<EffectState>,
) -> Option<ExtBackgroundEffectManagerV1> {
    globals.bind(handle, 1..=1, ()).ok()
}

/// Runs until the process ends.
pub fn run(
    loaded: Loaded,
    top: f32,
    mut controls: UnboundedReceiver<Asked>,
    mut workspaces: Option<UnboundedReceiver<Snapshot>>,
    (mut sittings, changes): (UnboundedReceiver<Sitting>, UnboundedSender<&'static str>),
) -> Result<(), String> {
    let conn =
        Connection::connect_to_env().map_err(|error| format!("no Wayland display: {error}"))?;
    let (globals, mut queue) =
        registry_queue_init(&conn).map_err(|error| format!("no Wayland globals: {error}"))?;
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh)
        .map_err(|error| format!("no Wayland compositor: {error}"))?;
    let layer_shell =
        LayerShell::bind(&globals, &qh).map_err(|error| format!("no layer shell: {error}"))?;
    let blur_queue = conn.new_event_queue::<EffectState>();
    let blur_handle = blur_queue.handle();
    let blur_manager = bind(&globals, &blur_handle);
    let idle_manager = globals.bind(&blur_handle, 1..=1, ()).ok();
    let mut scale_queue = conn.new_event_queue::<Scales>();
    let scale_handle = scale_queue.handle();
    let viewporter = globals.bind(&scale_handle, 1..=1, ()).ok();
    let fractional = globals.bind(&scale_handle, 1..=1, ()).ok();
    let cursors = globals.bind(&scale_handle, 1..=1, ()).ok();
    let presentation: Option<WpPresentation> = globals.bind(&scale_handle, 1..=2, ()).ok();
    let mut scales = Scales::default();

    let config = Startup::new(&loaded.config, top);
    let mut app = App {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        seat_state: SeatState::new(&globals, &qh),
        compositor,
        layer_shell,
        conn: conn.clone(),
        blur_manager,
        blur_handle,
        idle_manager,
        scale_handle,
        viewporter,
        fractional,
        cursors,
        cursor: None,
        cursor_at: None,
        key_repeat: Some(KEY_PACE),
        gpu: None,
        painter: Painter::new(),
        islands: Vec::new(),
        icon_scales: Vec::new(),
        pointer: None,
        keyboard: None,
        modifiers: Modifiers::default(),
        modifiers_fresh: false,
        repeat: None,
        held: None,
        covers: Vec::new(),
        grabbed: None,
        keyboard_on: None,
        glyphs: Glyphs::default(),
        resolving: None,
        features: Rc::default(),
        started: Arrivals::new(),
        config,
        loaded,
        before_sleep: None,
        workspaces: None,
        new_outputs: Vec::new(),
        changes,
        followed: false,
    };
    bar::measure_labels(&mut |title, size| app.painter.line(title, size, SEMIBOLD, 1.0).width);
    app.sync_before_sleep();
    app.run_features();
    app.resolve_glyphs();
    app.features
        .alert_batteries(app.loaded.config.features.battery.clone());

    let wake = Arc::new(Woken::new()?);
    let wake_fd = wake.fd()?;
    let waker = Waker::from(wake);
    let mut cx = Context::from_waker(&waker);
    let mut arrivals = std::mem::take(&mut app.started);

    loop {
        let turn = tracing::trace_span!("turn").entered();
        queue
            .dispatch_pending(&mut app)
            .map_err(|error| format!("the Wayland connection failed: {error}"))?;
        for output in std::mem::take(&mut app.new_outputs) {
            app.open(&qh, output);
        }
        for index in 0..app.islands.len() {
            let island = &app.islands[index];
            let waits = island.turn.again().is_some_and(|at| at > Instant::now());
            if island.configured && !island.has_surface() && !waits {
                app.start_drawing(index);
            }
        }

        let mut laps = Laps::start();
        drain(&mut arrivals, &mut cx, |arrival| arrival(&mut app));
        if app.painter.receive(&mut cx) {
            for island in &mut app.islands {
                island.redraw();
            }
        }
        laps.lap("arrivals");
        if let Some(gpu) = &app.gpu
            && app.painter.refresh_live(gpu)
        {
            for island in &mut app.islands {
                island.dirty = true;
            }
        }
        drain(&mut controls, &mut cx, |asked| app.answer(asked));
        drain(&mut sittings, &mut cx, |sitting| app.sit(sitting));
        if let Some(snapshots) = &mut workspaces {
            drain(snapshots, &mut cx, |snapshot| app.set_workspaces(snapshot));
        }
        if !app.started.is_empty() {
            arrivals.extend(std::mem::take(&mut app.started));
            drain(&mut arrivals, &mut cx, |arrival| arrival(&mut app));
        }
        if let Some(resolving) = &mut app.resolving
            && let Poll::Ready(glyphs) = Pin::new(resolving).poll(&mut cx)
        {
            app.resolving = None;
            if let Ok(glyphs) = glyphs {
                app.glyphs = glyphs;
                for island in &mut app.islands {
                    island.redraw();
                }
            }
        }

        let _ = scale_queue.dispatch_pending(&mut scales);
        for (surface, shown) in scales.shown.drain(..) {
            if let Some(island) = app.island_of(&surface) {
                island.beat.shown = Some(shown);
            }
        }
        for island in &mut app.islands {
            island.beat.clock = scales.clock;
        }
        for (surface, scale) in scales.scales.drain(..) {
            let gpu = app.gpu.as_ref();
            if let Some(island) = app
                .islands
                .iter_mut()
                .find(|island| island.layer().wl_surface() == &surface)
            {
                island.set_scale(scale, gpu);
            }
        }
        app.sync_icon_scales();

        let now = Instant::now();
        if let Some(mut repeat) = app.repeat.take() {
            if repeat.at <= now {
                app.key(&repeat.key);
                let every = app.key_repeat.unwrap_or(KEY_PACE).1;
                repeat.at = now + every;
            }
            app.repeat = Some(repeat);
        }
        for island in &mut app.islands {
            island.poll_menu(&mut cx);
            island.tick(now);
        }
        if app.painter.reclaim(now, app.gpu.as_mut()) {
            for island in &mut app.islands {
                island.forget_atlas();
            }
        }
        laps.lap("before");
        let mut drew = false;
        if let Some(gpu) = &app.gpu {
            for island in &mut app.islands {
                if island.wants_frame() {
                    drew = true;
                    if island.turn.start() {
                        let surface = island.layer().wl_surface();
                        surface.frame(&qh, FrameCallbackData(surface.clone()));
                    }
                    if let Some(presentation) = &presentation {
                        let surface = island.layer().wl_surface();
                        presentation.feedback(surface, &app.scale_handle, surface.clone());
                    }
                    island.frame(&app.glyphs, &mut app.painter, gpu, &app.compositor);
                }
            }
        }
        if drew {
            crate::tracy::frame();
        } else if let Some(gpu) = &app.gpu {
            for island in &mut app.islands {
                if island.warm_next(&app.glyphs, &mut app.painter, gpu) {
                    break;
                }
            }
        }
        laps.lap("draw");
        if app.gpu.as_ref().is_some_and(Gpu::lost) {
            warn!("opening the graphics device again");
            for island in &mut app.islands {
                island.clear_surface();
                island.forget_atlas();
                island.turn.unseen();
            }
            app.painter.empty();
            app.gpu = None;
            continue;
        }
        app.sync_screens();
        app.sync_covers(&qh);
        app.sync_cursor();
        laps.lap("sync");
        if let Some(total) = laps.over(SLOW_TURN) {
            tracing::debug!(
                target: "island::frames",
                total = ?total,
                stages = %laps,
                "slow turn"
            );
        }
        if let Some(manager) = &app.idle_manager {
            let awake = app.features.iter().any(|feature| feature.inhibits_idle());
            for island in &mut app.islands {
                island.keep_awake(awake, manager, &app.blur_handle);
            }
        }
        let until = app
            .islands
            .iter()
            .filter_map(Island::next_wake)
            .chain(app.repeat.as_ref().map(|repeat| repeat.at))
            .chain(app.painter.reclaim_at())
            .min();
        drop(turn);
        wait(
            (&mut queue, &mut app),
            (&mut scale_queue, &mut scales),
            &conn,
            &wake_fd,
            until,
        )?;
    }
}
