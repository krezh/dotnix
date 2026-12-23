//! The screensaver's Wayland connection and loop: a surface over every output, and the first key,
//! click or movement ends it.

use std::{
    sync::Arc,
    task::{Context, Waker},
    time::{Duration, Instant},
};

use futures::channel::mpsc::UnboundedReceiver;
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData, Region},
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
use tracing::{debug, info, warn};
use wayland_client::{
    Connection, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface},
};
use wayland_protocols::{
    ext::background_effect::v1::client::ext_background_effect_manager_v1::ExtBackgroundEffectManagerV1,
    wp::{
        fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
        presentation_time::client::wp_presentation::WpPresentation,
        viewporter::client::wp_viewporter::WpViewporter,
    },
};

use super::{
    Playing, Sea, Settings,
    pace::{Pace, interval},
    screen::{Screen, Shared},
    span::span,
};
use crate::{
    gpu::{EffectState, Gpu, Painter, Scales, Waves, Woken, drain, refresh_rate, wait},
    lock::Clock,
};

/// What compositors know it by.
const NAMESPACE: &str = "island-screensaver";
/// Moving the pointer this soon does not end it, such as by the hand that started it.
const SETTLES: Duration = Duration::from_millis(200);
/// The compositor is asked again for a screen that could not be drawn on within this.
const RETRY: Duration = Duration::from_secs(1);

struct App {
    registry_state: RegistryState,
    output_state: OutputState,
    seat_state: SeatState,
    compositor: CompositorState,
    layers: LayerShell,
    conn: Connection,
    scale_handle: QueueHandle<Scales>,
    viewporter: Option<WpViewporter>,
    fractional: Option<WpFractionalScaleManagerV1>,
    presentation: Option<WpPresentation>,
    effect_handle: QueueHandle<EffectState>,
    effects: Option<ExtBackgroundEffectManagerV1>,
    pointer: Option<wl_pointer::WlPointer>,
    /// Where the pointer was when it was first seen.
    pointer_from: Option<(f64, f64)>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    screens: Vec<Screen>,
    gpu: Option<(Gpu, Waves)>,
    painter: Painter,
    shared: Shared,
    playing: Playing,
    ends: Option<&'static str>,
}

impl App {
    fn open(&mut self, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        if self.screens.iter().any(|screen| screen.output == output) {
            return;
        }
        let info = self.output_state.info(&output);
        let surface = self.compositor.create_surface(qh);
        let layer = self.layers.create_layer_surface(
            qh,
            surface.clone(),
            Layer::Overlay,
            Some(NAMESPACE),
            Some(&output),
        );
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        layer.set_exclusive_zone(-1);
        let scale = info.as_ref().map_or(1, |info| info.scale_factor.max(1));
        let fractional = match (&self.viewporter, &self.fractional) {
            (Some(viewporter), Some(fractional)) => Some((
                viewporter.get_viewport(&surface, &self.scale_handle, ()),
                fractional.get_fractional_scale(&surface, &self.scale_handle, surface.clone()),
            )),
            _ => {
                surface.set_buffer_scale(scale);
                None
            }
        };
        if self.shared.settings.blur
            && let Some(effects) = &self.effects
            && let Ok(all) = Region::new(&self.compositor)
        {
            all.add(0, 0, i32::MAX, i32::MAX);
            effects
                .get_background_effect(&surface, &self.effect_handle, ())
                .set_blur_region(Some(all.wl_region()));
        }
        layer.commit();
        let rate = info.as_ref().and_then(refresh_rate).unwrap_or(0);
        debug!(
            output = info
                .as_ref()
                .and_then(|info| info.name.as_deref())
                .unwrap_or_default(),
            scale, rate, "playing on a screen"
        );
        self.screens.push(Screen::new(
            output,
            layer,
            fractional,
            info.and_then(|info| info.logical_position)
                .unwrap_or_default(),
            scale as f32,
            Pace::new(interval(self.shared.settings.fps, rate), Instant::now()),
        ));
    }

    /// Opens the graphics device, on the first screen that has a size.
    fn start_drawing(&mut self) -> Result<(), String> {
        let Some(screen) = self.screens.iter_mut().find(|screen| screen.size.0 > 0) else {
            return Ok(());
        };
        let gpu = screen.start_gpu(&self.conn, [1600.0, 900.0])?;
        let waves = Waves::new(&gpu);
        self.gpu = Some((gpu, waves));
        Ok(())
    }

    fn draw(&mut self, qh: &QueueHandle<Self>) {
        let Some((gpu, waves)) = &self.gpu else {
            return;
        };
        let now = Instant::now();
        let placed: Vec<_> = self.screens.iter().map(Screen::placed).collect();
        for screen in &mut self.screens {
            if !screen.due(now) {
                continue;
            }
            let others = placed
                .iter()
                .copied()
                .filter(|_| self.shared.settings.span_outputs);
            let scene = span(others, screen.placed(), screen.scale);
            if screen.turn.start() {
                let surface = screen.surface();
                surface.frame(qh, FrameCallbackData(surface.clone()));
            }
            if let Some(presentation) = &self.presentation {
                let surface = screen.surface();
                presentation.feedback(surface, &self.scale_handle, surface.clone());
            }
            screen.frame(
                &mut self.shared,
                (&self.playing, scene),
                (gpu, waves, &mut self.painter),
            );
        }
    }

    fn next_wake(&self) -> Option<Instant> {
        let screens = self.screens.iter();
        screens
            .flat_map(|screen| {
                let due = screen.turn.ready().then(|| {
                    if screen.has_window() {
                        screen.pace.due()
                    } else {
                        Instant::now() + RETRY
                    }
                });
                [screen.turn.again(), due]
            })
            .flatten()
            .chain(self.painter.reclaim_at())
            .min()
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
        let whole =
            |screen: &&mut Screen| screen.surface() == surface && screen.fractional.is_none();
        if let Some(screen) = self.screens.iter_mut().find(whole) {
            surface.set_buffer_scale(scale);
            screen.scale = scale as f32;
            if let Some((gpu, _)) = &self.gpu {
                screen.fit(gpu);
            }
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
        for screen in &mut self.screens {
            if screen.surface() == surface {
                screen.turn.answered();
            }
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

    fn new_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        self.open(qh, output);
    }

    fn update_output(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        let Some(info) = self.output_state.info(&output) else {
            return;
        };
        for screen in self.screens.iter_mut().filter(|one| one.output == output) {
            screen.position = info.logical_position.unwrap_or_default();
            let rate = refresh_rate(&info).unwrap_or(0);
            screen.pace.interval = interval(self.shared.settings.fps, rate);
        }
    }

    fn output_destroyed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        debug!("a screen went away");
        self.screens.retain(|screen| screen.output != output);
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        debug!("the compositor closed the screensaver on a screen");
        self.screens.retain(|screen| screen.layer() != layer);
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        if let Some(screen) = self.screens.iter_mut().find(|one| one.layer() == layer) {
            screen.size = configure.new_size;
            if let Some((gpu, _)) = &self.gpu {
                screen.fit(gpu);
            }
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
                Ok(pointer) => self.pointer = Some(pointer),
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
            pointer.release();
        }
        if capability == Capability::Keyboard
            && let Some(keyboard) = self.keyboard.take()
        {
            keyboard.release();
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl PointerHandler for App {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        pointer: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            match event.kind {
                PointerEventKind::Enter { serial } => {
                    pointer.set_cursor(serial, None, 0, 0);
                    self.pointer_from = Some(event.position);
                }
                PointerEventKind::Motion { .. } => {
                    if self.playing.elapsed() < SETTLES {
                        self.pointer_from = Some(event.position);
                    }
                    let from = *self.pointer_from.get_or_insert(event.position);
                    let moved = (event.position.0 - from.0).hypot(event.position.1 - from.1);
                    if moved > f64::from(self.shared.settings.motion_threshold) {
                        self.ends = Some("the pointer moved");
                    }
                }
                PointerEventKind::Press { .. } => self.ends = Some("a button was pressed"),
                PointerEventKind::Axis { .. } => self.ends = Some("the pointer scrolled"),
                _ => {}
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
        _: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
    ) {
    }

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
        self.ends = Some("a key was pressed");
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
        _: KeyEvent,
    ) {
    }

    fn update_repeat_info(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: RepeatInfo,
    ) {
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        _: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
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

/// Plays until something is touched or `locked` says the session is.
pub fn run(
    settings: Settings,
    playing: Playing,
    mut locked: UnboundedReceiver<()>,
) -> Result<(), String> {
    let conn =
        Connection::connect_to_env().map_err(|error| format!("no Wayland display: {error}"))?;
    let (globals, mut queue) =
        registry_queue_init(&conn).map_err(|error| format!("no Wayland globals: {error}"))?;
    let qh = queue.handle();
    let mut scale_queue = conn.new_event_queue::<Scales>();
    let scale_handle = scale_queue.handle();
    let mut scales = Scales::default();
    let mut effect_queue = conn.new_event_queue::<EffectState>();
    let effect_handle = effect_queue.handle();
    let wake = Arc::new(Woken::new()?);
    let wake_fd = wake.fd()?;
    let waker = Waker::from(wake);
    let mut cx = Context::from_waker(&waker);
    let mut app = App {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        seat_state: SeatState::new(&globals, &qh),
        compositor: CompositorState::bind(&globals, &qh)
            .map_err(|error| format!("no Wayland compositor: {error}"))?,
        layers: LayerShell::bind(&globals, &qh)
            .map_err(|error| format!("no layer shell: {error}"))?,
        conn: conn.clone(),
        viewporter: globals.bind(&scale_handle, 1..=1, ()).ok(),
        fractional: globals.bind(&scale_handle, 1..=1, ()).ok(),
        presentation: globals.bind(&scale_handle, 1..=2, ()).ok(),
        scale_handle,
        effects: globals.bind(&effect_handle, 1..=1, ()).ok(),
        effect_handle,
        pointer: None,
        pointer_from: None,
        keyboard: None,
        screens: Vec::new(),
        gpu: None,
        painter: Painter::new(),
        shared: Shared {
            settings,
            sea: Sea::new(playing.seed),
            clock: Clock::new(),
        },
        playing,
        ends: None,
    };
    info!("the screensaver plays");
    loop {
        let failed =
            |error: &dyn std::fmt::Display| format!("the Wayland connection failed: {error}");
        queue
            .dispatch_pending(&mut app)
            .map_err(|error| failed(&error))?;
        effect_queue
            .dispatch_pending(&mut EffectState)
            .map_err(|error| failed(&error))?;
        scale_queue
            .dispatch_pending(&mut scales)
            .map_err(|error| failed(&error))?;
        for (surface, shown) in scales.shown.drain(..) {
            for screen in &mut app.screens {
                if *screen.surface() == surface {
                    screen.beat.shown = Some(shown);
                }
            }
        }
        for screen in &mut app.screens {
            screen.beat.clock = scales.clock;
        }
        drain(&mut locked, &mut cx, |()| {
            app.ends = Some("the session was locked")
        });
        if let Some(because) = app.ends {
            info!(because, "the screensaver ends");
            break;
        }
        for (surface, scale) in scales.scales.drain(..) {
            for screen in &mut app.screens {
                if *screen.surface() == surface && screen.scale != scale {
                    screen.scale = scale;
                    if let Some((gpu, _)) = &app.gpu {
                        screen.fit(gpu);
                    }
                }
            }
        }
        if app.gpu.is_none() {
            app.start_drawing()?;
        }
        app.painter.receive(&mut cx);
        let now = Instant::now();
        app.painter
            .reclaim(now, app.gpu.as_mut().map(|(gpu, _)| gpu));
        if let Some((gpu, _)) = &app.gpu {
            if gpu.lost() {
                return Err("lost the graphics device".to_owned());
            }
            for screen in &mut app.screens {
                screen.turn.elapse(now);
                if !screen.has_window() {
                    screen.fit(gpu);
                }
            }
        }
        app.draw(&qh);
        let until = app.next_wake();
        wait(
            (&mut queue, &mut app),
            (&mut scale_queue, &mut scales),
            &conn,
            &wake_fd,
            until,
        )?;
    }
    Ok(())
}
