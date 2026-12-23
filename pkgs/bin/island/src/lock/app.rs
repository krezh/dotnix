//! The lock's Wayland connection and loop: every output gets a screen, and what is typed, pointed
//! at or heard is applied as it arrives.

use std::{
    os::fd::OwnedFd,
    sync::{Arc, mpsc as channel},
    task::{Context, Waker},
    time::{Duration, Instant},
};

use chrono::Local;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData},
    delegate_registry,
    output::{OutputHandler, OutputInfo, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers, RepeatInfo},
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
    },
    session_lock::{
        SessionLock, SessionLockHandler, SessionLockState, SessionLockSurface,
        SessionLockSurfaceConfigure,
    },
    shell::wlr_layer::{Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
};
use tracing::{debug, info, warn};
use wayland_client::{
    Connection, EventQueue, QueueHandle,
    globals::registry_queue_init,
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface},
};
use wayland_protocols::wp::{
    cursor_shape::v1::client::{
        wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1},
        wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
    },
    fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
    presentation_time::client::wp_presentation::WpPresentation,
    viewporter::client::wp_viewporter::WpViewporter,
};

use super::{
    auth::Checker,
    clock::Clock,
    entry::{Entry, Phase},
    field::Field,
    greeting::Greeting,
    item::Item,
    keyboard::{Keyboard, Keystroke},
    news::{self, News},
    overlay::{self, Overlay},
    papers::Papers,
    pick::Pick,
    run::Stopped,
    saver::Saver,
    screen::{Scaled, Screen},
    session,
    settings::Settings,
    shot::{self, Pixels},
    sleep::Hold,
    view::{Shared, Song, View},
    wallpaper::{self, Wallpaper, Wallpapers},
    watchdog::Watchdog,
};
use crate::{
    compositor,
    features::{
        Feed,
        media::{self, Control, Player, Players},
    },
    gpu::{
        Backdrop, Clearing, Gpu, Painter, Scales, Waves, Woken, doze, drain, wait_with, wipe_event,
    },
    portrait::{Portrait, Sitter, Wanted},
    profile, resume, screensaver, supervisor,
    time::instant_at,
};

/// Locking waits no longer than this for the running island to say how it looks.
const SITTING: Duration = Duration::from_millis(300);
/// And under the screensaver, which goes on meanwhile, than this for the wallpapers.
const READING: Duration = Duration::from_millis(700);
/// Moving the pointer this far takes the lock back while it can be.
const NUDGE: f32 = 40.0;
/// The session is given back this long after the glass starts back, however far it has got.
const BACK_WITHIN: Duration = Duration::from_millis(1100);
const LEFT_BUTTON: u32 = 0x110;

/// What the lock starts with.
pub struct Start {
    pub settings: Settings,
    pub screensaver: screensaver::Settings,
    pub grace: Duration,
    /// The windows are left out of the way there, as where the screen is locked already or the
    /// machine goes to sleep and would wake showing them.
    pub hidden: bool,
    /// Called once the screen is locked.
    pub locked: Box<dyn FnOnce()>,
    /// Called once it is locked and can no longer be taken back without the password.
    pub safe: Box<dyn FnOnce()>,
    /// Called once it no longer is, though the glass may still be on its way back.
    pub unlocked: Box<dyn FnOnce()>,
    pub leaving: Box<dyn Fn()>,
    /// Shown as a login screen, rather than over a session.
    pub greeting: Option<Greeting>,
}

struct App {
    registry_state: RegistryState,
    output_state: OutputState,
    seat_state: SeatState,
    compositor: CompositorState,
    conn: Connection,
    scale_handle: QueueHandle<Scales>,
    viewporter: Option<WpViewporter>,
    fractional: Option<WpFractionalScaleManagerV1>,
    cursors: Option<WpCursorShapeManagerV1>,
    cursor: Option<WpCursorShapeDeviceV1>,
    /// The last time the pointer came onto a screen, and how it looks.
    cursor_at: Option<(u32, Option<Shape>)>,
    pointer: Option<wl_pointer::WlPointer>,
    /// Where the pointer was when the lock first saw it.
    pointer_from: Option<(f32, f32)>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    keys: Keyboard,
    gpu: Option<(Gpu, Backdrop)>,
    /// Only where the lock goes on from the screensaver.
    waves: Option<Waves>,
    /// The waves that flow in the glass, if any are to.
    flow: Option<Saver>,
    painter: Painter,
    screens: Vec<Screen>,
    shared: Shared,
    layers: Option<LayerShell>,
    lock: Option<SessionLock>,
    locked: Option<Box<dyn FnOnce()>>,
    /// Taken once the lock is safe, as it lets the machine sleep.
    safe: Option<(Box<dyn FnOnce()>, Option<Hold>)>,
    /// Taken once the session is given back.
    unlocked: Option<Box<dyn FnOnce()>>,
    leaves: Box<dyn Fn()>,
    /// The compositor took the lock away, or never gave it.
    finished: bool,
    checker: Checker,
    player: Option<Player>,
    island: Option<Arc<Sitter>>,
    portraits: Vec<Portrait>,
    wallpapers: Wallpapers,
    news: UnboundedSender<News>,
    /// Outputs that came once the lock was running, or before it was.
    new_outputs: Vec<wl_output::WlOutput>,
    /// Something changed what the screens should show.
    aims: bool,
    leaving: bool,
    back_at: Option<Instant>,
    /// The sessions a login screen picks from, and the one picked.
    sessions: Option<(Vec<String>, Arc<std::sync::atomic::AtomicUsize>)>,
}

/// How many pixels the output has for each logical one, as far as it can be told yet.
fn scale_of(info: &OutputInfo) -> f32 {
    let mode = info.modes.iter().find(|mode| mode.current);
    let real = mode.map(|mode| mode.dimensions.0.max(mode.dimensions.1));
    let logical = info.logical_size.map(|(width, height)| width.max(height));
    match (real, logical) {
        (Some(real), Some(logical)) if real > 0 && logical > 0 => real as f32 / logical as f32,
        _ => info.scale_factor as f32,
    }
}

impl App {
    /// What `surface` is scaled with, where the compositor can.
    fn scaled(&self, surface: &wl_surface::WlSurface) -> Scaled {
        let (viewporter, fractional) = self.viewporter.as_ref().zip(self.fractional.as_ref())?;
        Some((
            viewporter.get_viewport(surface, &self.scale_handle, ()),
            fractional.get_fractional_scale(surface, &self.scale_handle, surface.clone()),
        ))
    }

    /// A screen for `output`, still without a role.
    fn open(&mut self, qh: &QueueHandle<Self>, output: wl_output::WlOutput) {
        if self.screens.iter().any(|screen| screen.output == output) {
            return;
        }
        let Some(info) = self.output_state.info(&output) else {
            return;
        };
        let name = info.name.clone().unwrap_or_default();
        let scale = scale_of(&info);
        let size = info
            .logical_size
            .map_or((1600.0, 900.0), |(w, h)| (w as f32, h as f32));
        let portrait = self
            .portraits
            .iter()
            .position(|portrait| portrait.output == name)
            .map(|index| self.portraits.swap_remove(index));
        debug!(
            output = name,
            width = size.0,
            height = size.1,
            scale,
            bar = portrait.is_some(),
            "covering a screen"
        );
        let surface = self.compositor.create_surface(qh);
        let windows = portrait
            .iter()
            .flat_map(|portrait| &portrait.windows)
            .map(|window| window.map(|side| side * scale))
            .collect();
        let mut view = View::new(&name, size, portrait, scale);
        view.main = self.screens.iter().all(|screen| !screen.view.main);
        view.pick = self
            .sessions
            .as_ref()
            .map(|(names, chosen)| Pick::new(names.clone(), chosen.clone()));
        let papers = Papers::new(self.shared.settings.transition);
        let scaled = self.scaled(&surface);
        let mut screen = Screen::new((output, name), surface.clone(), scaled, scale, papers, view);
        screen.windows = windows;
        if !screen.has_fractional() {
            screen.scale = info.scale_factor as f32;
            surface.set_buffer_scale(info.scale_factor);
        }
        self.screens.push(screen);
    }

    /// Makes `name`'s screen the one with the password field.
    fn lead(&mut self, name: &str) {
        if !self.screens.iter().any(|screen| screen.name == name) {
            return;
        }
        debug!(
            output = name,
            "the password field goes on the focused screen"
        );
        for screen in &mut self.screens {
            screen.view.main = screen.name == name;
        }
    }

    /// Opens the graphics device, on the first screen's surface.
    fn start_drawing(&mut self) -> Result<(), String> {
        let screen = self.screens.first_mut().ok_or("there is no screen")?;
        let gpu = screen.start_gpu(&self.conn, [1600.0, 900.0])?;
        let backdrop = Backdrop::new(&gpu);
        self.gpu = Some((gpu, backdrop));
        Ok(())
    }

    fn take_shots(&mut self, globals: &wayland_client::globals::GlobalList) {
        let Some((gpu, backdrop)) = &self.gpu else {
            return;
        };
        let mut clearing = None;
        let outputs: Vec<_> = self
            .screens
            .iter()
            .map(|screen| screen.output.clone())
            .collect();
        let shots = shot::take(&self.conn, globals, &outputs);
        for (screen, shot) in self.screens.iter_mut().zip(shots) {
            // A turned output's picture comes as the panel sees it, not as it is looked at.
            let upright = self
                .output_state
                .info(&screen.output)
                .is_some_and(|info| info.transform == wl_output::Transform::Normal);
            let Some(mut shot) = shot.filter(|_| upright) else {
                debug!(
                    output = screen.name,
                    upright, "no picture of the screen to grow out of"
                );
                continue;
            };
            let picture = match &mut shot.pixels {
                Pixels::Shared(image) => backdrop.shared(image),
                Pixels::Mapped(buffer) => {
                    Some(backdrop.picture(shot.size.into(), buffer.pixels(), true))
                }
            };
            let Some(mut picture) = picture else {
                continue;
            };
            // Left in, they would stand still under those that go on.
            if let Some(saver) = &screen.saver {
                let clearing = clearing.get_or_insert_with(|| Clearing::new(gpu));
                let at = shot.at.and_then(instant_at).unwrap_or_else(Instant::now);
                let look = saver.look(screen.scale, 0.0, at);
                let written = saver.written(shot.size, screen.scale);
                picture = clearing.clear(gpu, &picture, &look, written);
            }
            if !screen.papers.real {
                screen.papers.stand_in(picture.clone());
            }
            screen.shot = Some(picture);
        }
    }

    /// Where every screen is among the others, as far as it can be told yet.
    fn placed(&self) -> Vec<screensaver::Placed> {
        let placed = |screen: &Screen| {
            let info = self.output_state.info(&screen.output);
            let size = info.as_ref().and_then(|info| info.logical_size);
            let at = info.and_then(|info| info.logical_position);
            let (width, height) = size.unwrap_or_default();
            (at.unwrap_or_default(), (width as f32, height as f32))
        };
        self.screens.iter().map(placed).collect()
    }

    /// Asks for every screen's wallpaper and waits a little for them; whether all came.
    fn await_papers(&mut self, wake: &OwnedFd, mut reads: impl FnMut(&mut Self)) -> bool {
        let placed = self.placed();
        let canvases = self
            .screens
            .iter()
            .zip(&placed)
            .map(|(screen, (_, size))| wallpaper::Canvas {
                output: screen.name.clone(),
                size: (
                    (size.0 * screen.scale).round() as u32,
                    (size.1 * screen.scale).round() as u32,
                ),
            })
            .collect();
        self.wallpapers.screens(canvases);
        let until = Instant::now() + READING;
        loop {
            reads(self);
            if self.screens.iter().all(|screen| screen.papers.real) {
                return true;
            }
            if Instant::now() >= until {
                return false;
            }
            doze(wake, until);
        }
    }

    /// Goes on from the screensaver, if one plays and there are wallpapers to put under it in time.
    fn find_saver(
        &mut self,
        settings: &screensaver::Settings,
        wake: &OwnedFd,
        reads: impl FnMut(&mut Self),
    ) {
        let Some(saver) = Saver::find(settings) else {
            debug!("no screensaver to go on from");
            return;
        };
        if !self.await_papers(wake, reads) {
            info!("no wallpapers in time to go on from the screensaver");
            return;
        }
        let placed = self.placed();
        if let Some((gpu, _)) = &self.gpu {
            self.waves = Some(Waves::new(gpu));
        }
        for (screen, own) in self.screens.iter_mut().zip(&placed) {
            screen.saver = Some(saver.on(*own, &placed));
        }
        info!("going on from the screensaver");
    }

    /// Gives every screen its part of what flows in the glass.
    fn let_flow(&mut self) {
        let Some(flow) = self.flow.clone() else {
            return;
        };
        let placed = self.placed();
        for (screen, own) in self.screens.iter_mut().zip(&placed) {
            screen.flow = Some(flow.on(*own, &placed));
        }
    }

    /// Gives every screen without one its part of the lock.
    fn cover(&mut self, qh: &QueueHandle<Self>) {
        let Some(lock) = self.lock.as_ref().filter(|_| self.unlocked.is_some()) else {
            return;
        };
        for screen in &mut self.screens {
            screen.cover(|surface, output| lock.create_lock_surface(surface, output, qh));
        }
    }

    /// Puts up what the glass goes back on, with nothing to see on it. Done as the lock comes, as
    /// it would hold up the first frames once that is there.
    fn lay_over(&mut self, qh: &QueueHandle<Self>) {
        let Some(layers) = &self.layers else {
            return;
        };
        for index in 0..self.screens.len() {
            let screen = &self.screens[index];
            if screen.has_overlay() || screen.is_over() {
                continue;
            }
            let surface = self.compositor.create_surface(qh);
            let scaled = self.scaled(&surface);
            if scaled.is_none() {
                surface.set_buffer_scale(screen.scale as i32);
            }
            let layer = layers.create_layer_surface(
                qh,
                surface,
                Layer::Overlay,
                Some(overlay::NAMESPACE),
                Some(&screen.output),
            );
            let overlay = Overlay::new(layer, scaled, &self.compositor);
            self.screens[index].set_overlay(overlay);
        }
    }

    fn is_locked(&self) -> bool {
        self.unlocked.is_some() && self.lock.as_ref().is_some_and(SessionLock::is_locked)
    }

    /// Tells once the screen is locked and past its grace, and lets the machine sleep.
    fn mind_safe(&mut self, now: Instant) {
        if self.safe.is_none() || !self.is_locked() || self.shared.entry.grace(now).is_some() {
            return;
        }
        if let Some((safe, hold)) = self.safe.take() {
            info!("the screen is locked for good, the machine may sleep");
            if let Some(mut hold) = hold {
                hold.release();
            }
            safe();
        }
    }

    /// Gives the session back.
    fn unlock(&mut self) -> Result<(), String> {
        let Some(unlocked) = self.unlocked.take() else {
            return Ok(());
        };
        if let Some(lock) = &self.lock {
            lock.unlock();
        }
        self.conn
            .flush()
            .map_err(|error| format!("cannot unlock the screen: {error}"))?;
        info!("the screen is unlocked");
        unlocked();
        Ok(())
    }

    fn tell_wallpapers(&self) {
        // Told of fewer, the others' would be read again once they have their size too.
        if self.screens.iter().any(|screen| screen.size.0 == 0) {
            return;
        }
        let canvases = self
            .screens
            .iter()
            .map(|screen| wallpaper::Canvas {
                output: screen.name.clone(),
                size: screen.buffer_size(),
            })
            .collect();
        self.wallpapers.screens(canvases);
    }

    fn show_wallpaper(&mut self, wallpaper: &Wallpaper, now: Instant) {
        let Some((_, backdrop)) = &self.gpu else {
            return;
        };
        let (width, height) = wallpaper.image.dimensions();
        for screen in &mut self.screens {
            if screen.name == wallpaper.output {
                let picture = backdrop.picture([width, height], &wallpaper.image, false);
                screen.papers.push(picture, now);
                screen.dirty = true;
            }
        }
        self.aims = true;
    }

    fn play(&mut self, players: &Players) {
        let shared = &mut self.shared;
        shared.has_song = false;
        if let Some(track) = players.current().filter(|track| !track.title.is_empty()) {
            shared.has_song = true;
            shared.song = Song {
                title: track.title.clone(),
                artist: track.artist.clone(),
                art: track.art.clone(),
                playing: track.playing,
            };
        }
        self.touch();
    }

    fn hear(&mut self, news: News, now: Instant) {
        match news {
            News::Bars(portraits) => {
                for portrait in portraits {
                    let scaled = |screen: &&mut Screen| screen.name == portrait.output;
                    if let Some(screen) = self.screens.iter_mut().find(scaled) {
                        let scale = screen.scale;
                        screen.view.redress(portrait, scale);
                    }
                }
            }
            News::Missed(missed) => self.shared.missed = missed,
            News::Refused(reason) => {
                warn!("{reason}");
                self.shared.entry.complain(reason);
            }
            News::Unlock => self.shared.entry.leave(now),
            News::Sleeping => {
                debug!("the machine is going to sleep");
                self.shared.entry.end_grace();
            }
            News::Woke => {
                debug!("the machine woke up");
                self.shared.entry.end_grace();
            }
        }
        self.touch();
    }

    /// Looks at everything again, and draws it.
    fn touch(&mut self) {
        self.aims = true;
        for screen in &mut self.screens {
            screen.dirty = true;
        }
    }

    fn key(&mut self, key: &Keystroke, now: Instant) {
        if matches!(key, Keystroke::Escape) {
            let picks = self
                .screens
                .iter_mut()
                .filter_map(|screen| screen.view.pick.as_mut());
            let open: Vec<_> = picks.filter(|pick| pick.open).collect();
            if !open.is_empty() {
                for pick in open {
                    pick.close();
                }
                self.touch();
                return;
            }
        }
        self.aims |= self.checker.key(&mut self.shared.entry, key, now);
    }

    fn pressed(&self, item: Item) {
        let control = match item {
            Item::Previous => Control::Previous,
            Item::Play => Control::PlayPause,
            Item::Next => Control::Next,
            _ => return news::act(item, self.news.clone()),
        };
        if let Some(player) = &self.player {
            player.send(control);
        }
    }

    /// Takes the lock back once the pointer has been moved far enough, while it can be.
    fn nudged(&mut self, at: (f32, f32), now: Instant) {
        let from = *self.pointer_from.get_or_insert(at);
        let far = (at.0 - from.0).hypot(at.1 - from.1) > NUDGE;
        if far && self.shared.entry.grace(now).is_some() {
            debug!("the pointer moved in time to take the lock back");
            self.shared.entry.leave(now);
            self.aims = true;
        }
    }

    fn sync_cursor(&mut self) {
        let Some((serial, shown)) = self.cursor_at else {
            return;
        };
        let wanted = if self.screens.iter().any(|screen| screen.view.over_button()) {
            Shape::Pointer
        } else if self.screens.iter().any(|screen| screen.view.over_field()) {
            Shape::Text
        } else {
            Shape::Default
        };
        if shown != Some(wanted) {
            if let Some(device) = &self.cursor {
                device.set_shape(serial, wanted);
            }
            self.cursor_at = Some((serial, Some(wanted)));
        }
    }

    /// Sends everything where it belongs now.
    fn aim(&mut self, now: Instant) {
        self.shared.field.aim(&self.shared.entry, now);
        for screen in &mut self.screens {
            let wallpaper = screen.papers.real || screen.shot.is_none();
            screen.view.aim(&self.shared, wallpaper, now);
            screen.dirty = true;
        }
    }

    /// Starts and follows the way back; whether the session is to be given back now.
    fn left(&mut self, now: Instant) -> bool {
        let phase = self.shared.entry.phase;
        if matches!(phase, Phase::Leaving | Phase::Open) && !self.leaving {
            self.leaving = true;
            debug!("on the way back to the session");
            (self.leaves)();
            if let Some((gpu, _)) = &self.gpu {
                for screen in &self.screens {
                    screen.make_ready(gpu);
                }
            }
            if let Some(island) = &self.island {
                news::refresh(island.clone(), self.news.clone());
            }
        }
        if phase != Phase::Open {
            return false;
        }
        let until = *self.back_at.get_or_insert(now + BACK_WITHIN);
        let given = self.unlocked.is_none() || self.is_locked();
        let landed = self.screens.iter().all(|screen| screen.view.landed());
        given && (landed || now >= until)
    }

    /// Moves every screen onto its overlay, as the glass starts back; whether it did.
    fn hand_over(&mut self) -> bool {
        let goes = self.shared.entry.phase == Phase::Open
            && self.is_locked()
            && self.screens.iter().all(Screen::hands_over);
        if goes {
            debug!("the glass goes on over the session");
            self.screens.iter_mut().for_each(Screen::hand_over);
        }
        goes
    }

    fn draw(&mut self, qh: &QueueHandle<Self>, presentation: Option<&WpPresentation>) {
        let Some((gpu, backdrop)) = &self.gpu else {
            return;
        };
        let now = Instant::now();
        for screen in &mut self.screens {
            if !screen.ready() || !screen.moving(&mut self.shared, now) {
                continue;
            }
            if screen.turn.start() {
                let surface = screen.surface().clone();
                let data = FrameCallbackData(surface.clone());
                surface.frame(qh, data);
            }
            if let Some(presentation) = presentation {
                let surface = screen.surface().clone();
                presentation.feedback(&surface, &self.scale_handle, surface.clone());
            }
            let drawn = (gpu, backdrop, self.waves.as_ref());
            screen.frame(&mut self.shared, drawn, &mut self.painter);
        }
    }

    fn next_wake(&self) -> Option<Instant> {
        let now = Instant::now();
        let screens = self.screens.iter();
        screens
            .filter_map(|screen| screen.turn.again())
            .chain(self.shared.entry.next_tick())
            .chain(self.keys.next())
            .chain(self.painter.reclaim_at())
            .chain(self.back_at)
            .chain([now + Clock::next(&Local::now())])
            .min()
    }
}

impl SessionLockHandler for App {
    fn locked(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
        info!("the screen is locked");
        if let Some(locked) = self.locked.take() {
            locked();
        }
    }

    fn finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
        debug!("the compositor ended the lock");
        self.finished = true;
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: SessionLockSurface,
        configure: SessionLockSurfaceConfigure,
        _: u32,
    ) {
        let Some((gpu, backdrop)) = &self.gpu else {
            return;
        };
        let covered = |screen: &&mut Screen| screen.surface() == surface.wl_surface();
        let Some(screen) = self.screens.iter_mut().find(covered) else {
            return;
        };
        let first = screen.size.0 == 0;
        screen.size = configure.new_size;
        screen.fit(gpu, backdrop);
        if first && let Some(saver) = &screen.saver {
            let face = saver.face((screen.size.0 as f32, screen.size.1 as f32));
            let now = Instant::now();
            screen.view.take_over(&self.shared, face.as_ref(), now);
        } else if first && self.sessions.is_some() {
            screen.view.arrive(&self.shared, Instant::now());
        } else if first && screen.shot.is_none() {
            // There is nothing to grow out of, so it is simply locked.
            screen.view.aim(&self.shared, true, Instant::now());
            screen.view.settle();
        }
        self.aims = true;
        self.tell_wallpapers();
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        for screen in &mut self.screens {
            screen.close_overlay(layer);
        }
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        let Some((gpu, _)) = &self.gpu else {
            return;
        };
        for screen in &mut self.screens {
            screen.fit_overlay(gpu, layer, configure.new_size);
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
        let whole = |screen: &&mut Screen| screen.surface() == surface && !screen.has_fractional();
        if let Some(screen) = self.screens.iter_mut().find(whole) {
            surface.set_buffer_scale(scale);
            screen.scale = scale as f32;
            if let Some((gpu, backdrop)) = &self.gpu {
                screen.fit(gpu, backdrop);
            }
            self.tell_wallpapers();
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
        let drawn = |screen: &&mut Screen| screen.surface() == surface;
        if let Some(screen) = self.screens.iter_mut().find(drawn) {
            screen.turn.answered();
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

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    fn output_destroyed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        self.new_outputs.retain(|new| *new != output);
        for gone in self.screens.iter().filter(|screen| screen.output == output) {
            debug!(output = gone.name, "a screen went away");
        }
        self.screens.retain(|screen| screen.output != output);
        if self.screens.iter().all(|screen| !screen.view.main)
            && let Some(screen) = self.screens.first_mut()
        {
            screen.view.main = true;
        }
        self.touch();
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
        }
        if capability == Capability::Keyboard
            && let Some(keyboard) = self.keyboard.take()
        {
            keyboard.release();
            self.keys.let_go();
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
        let now = Instant::now();
        for event in events {
            let at = (event.position.0 as f32, event.position.1 as f32);
            match event.kind {
                PointerEventKind::Enter { serial } => {
                    self.cursor_at = Some((serial, None));
                    self.pointer_from = None;
                    self.nudged(at, now);
                }
                PointerEventKind::Motion { .. } => self.nudged(at, now),
                _ => {}
            }
            let under = |screen: &&mut Screen| screen.surface() == &event.surface;
            let Some(screen) = self.screens.iter_mut().find(under) else {
                continue;
            };
            let mut pressed = None;
            screen.dirty |= match event.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    screen.view.point(Some(at))
                }
                PointerEventKind::Leave { .. } => screen.view.point(None),
                PointerEventKind::Press { button, .. } if button == LEFT_BUTTON => {
                    screen.view.press(&self.shared.entry)
                }
                PointerEventKind::Release { button, .. } if button == LEFT_BUTTON => {
                    pressed = screen.view.release(&self.shared.entry);
                    true
                }
                _ => false,
            };
            if let Some(item) = pressed {
                self.pressed(item);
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
        self.keys.let_go();
    }

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        let now = Instant::now();
        if let Some(key) = self.keys.press(event, now) {
            self.key(&key, now);
        }
    }

    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        mut event: KeyEvent,
    ) {
        wipe_event(&mut event);
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.keys.release(event);
    }

    fn update_repeat_info(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        info: RepeatInfo,
    ) {
        self.keys.set_pace(info);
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
        self.keys.modifiers = modifiers;
        if self.shared.entry.caps != modifiers.caps_lock {
            self.shared.entry.caps = modifiers.caps_lock;
            self.aims = true;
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

/// Asks the running island how its bars look, on a thread so a stuck one holds nothing up.
fn sit() -> channel::Receiver<(Arc<Sitter>, Vec<Portrait>)> {
    let (answer, answered) = channel::channel();
    supervisor::spawn("island-lock-sit", move || {
        if let Some(island) = Sitter::find() {
            let portraits = island.look(Wanted {
                picture: true,
                rested: false,
            });
            let _ = answer.send((Arc::new(island), portraits));
        }
    });
    answered
}

/// Takes in the outputs there are.
fn settle(queue: &mut EventQueue<App>, app: &mut App) -> Result<(), String> {
    for _ in 0..2 {
        queue
            .roundtrip(app)
            .map_err(|error| format!("the Wayland connection failed: {error}"))?;
    }
    Ok(())
}

/// Locks the screen and runs until it is unlocked.
pub fn run(start: Start, checker: Checker, mut watchdog: Watchdog) -> Result<(), Stopped> {
    let greets = start.greeting.is_some();
    let sitting = (!greets).then(sit);
    let conn =
        Connection::connect_to_env().map_err(|error| format!("no Wayland display: {error}"))?;
    let (globals, mut queue) =
        registry_queue_init(&conn).map_err(|error| format!("no Wayland globals: {error}"))?;
    let qh = queue.handle();
    let mut scale_queue = conn.new_event_queue::<Scales>();
    let scale_handle = scale_queue.handle();
    let presentation: Option<WpPresentation> = globals.bind(&scale_handle, 1..=2, ()).ok();
    let mut scales = Scales::default();
    let locks = SessionLockState::new(&globals, &qh);

    let wake = Arc::new(Woken::new()?);
    let wake_fd = wake.fd()?;
    let waker = Waker::from(wake);
    let mut cx = Context::from_waker(&waker);
    let (news, mut heard) = unbounded();
    let hold = (!profile::preview() && !greets).then(|| Hold::take(news.clone()));
    let (walls, mut papers) = unbounded();
    let (songs, mut players): (_, UnboundedReceiver<Players>) = unbounded();
    let now = Instant::now();
    let mut painter = Painter::new();
    painter.vary();
    let (notes, sessions, face, name, holds) = match start.greeting {
        Some(greeting) => (
            greeting.notes,
            Some((greeting.sessions, greeting.chosen)),
            greeting.face,
            Some(greeting.name),
            greeting.holds,
        ),
        None => (None, None, None, None, None),
    };
    let mut field = Field::new(now);
    field.face = face;
    let mut app = App {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        seat_state: SeatState::new(&globals, &qh),
        compositor: CompositorState::bind(&globals, &qh)
            .map_err(|error| format!("no Wayland compositor: {error}"))?,
        conn: conn.clone(),
        viewporter: globals.bind(&scale_handle, 1..=1, ()).ok(),
        fractional: globals.bind(&scale_handle, 1..=1, ()).ok(),
        cursors: globals.bind(&scale_handle, 1..=1, ()).ok(),
        scale_handle,
        cursor: None,
        cursor_at: None,
        pointer: None,
        pointer_from: None,
        keyboard: None,
        keys: Keyboard::default(),
        gpu: None,
        waves: None,
        flow: None,
        painter,
        screens: Vec::new(),
        shared: Shared {
            entry: Entry::new(now, Duration::ZERO),
            field,
            clock: Clock::new(),
            song: Song::default(),
            has_song: false,
            missed: 0,
            grace: start.grace,
            settings: start.settings,
        },
        // A login screen has no session under it to go back to.
        layers: (!greets)
            .then(|| LayerShell::bind(&globals, &qh).ok())
            .flatten(),
        lock: None,
        locked: Some(start.locked),
        safe: Some((start.safe, hold)),
        unlocked: Some(start.unlocked),
        leaves: start.leaving,
        finished: false,
        checker,
        player: None,
        island: None,
        portraits: Vec::new(),
        wallpapers: Wallpapers::follow(notes, walls),
        news: news.clone(),
        new_outputs: Vec::new(),
        aims: true,
        leaving: false,
        back_at: None,
        sessions,
    };
    settle(&mut queue, &mut app)?;

    if let Some((island, portraits)) =
        sitting.and_then(|sitting| sitting.recv_timeout(SITTING).ok())
    {
        news::follow(island.clone(), news.clone());
        debug!(bars = portraits.len(), "island told how its bars look");
        app.island = Some(island);
        app.portraits = portraits;
    } else if !greets {
        debug!("island did not tell how its bars look in time");
    }
    let focused = app
        .portraits
        .iter()
        .find(|portrait| portrait.focused)
        .map(|portrait| portrait.output.clone())
        .or_else(|| compositor::backend().and_then(|backend| backend.focused_monitor()));
    for output in std::mem::take(&mut app.new_outputs) {
        app.open(&qh, output);
    }
    if let Some(focused) = focused {
        app.lead(&focused);
    }
    if !app.screens.is_empty() {
        app.start_drawing()?;
    }
    if app.shared.settings.flow {
        let fresh = || Saver::fresh(&start.screensaver);
        app.flow = Some(Saver::find(&start.screensaver).unwrap_or_else(fresh));
        app.let_flow();
    }
    if greets {
        // They come into the glass as it pours, so they had better be there.
        let came = app.await_papers(&wake_fd, |app| {
            drain(&mut papers, &mut cx, |paper| {
                app.show_wallpaper(&paper, Instant::now());
            });
        });
        if !came {
            info!("no wallpapers in time for the login screen");
        }
    } else if !start.hidden {
        app.find_saver(&start.screensaver, &wake_fd, |app| {
            drain(&mut papers, &mut cx, |paper| {
                app.show_wallpaper(&paper, Instant::now());
            });
        });
        app.take_shots(&globals);
    }
    let lock = locks
        .lock(&qh)
        .map_err(|error| Stopped::Refused(format!("the compositor cannot lock: {error}")))?;
    app.lock = Some(lock);
    app.lay_over(&qh);
    app.cover(&qh);
    debug!(grace = ?start.grace, screens = app.screens.len(), "asked the compositor to lock");
    app.shared.entry = Entry::new(Instant::now(), start.grace);
    app.shared.entry.name = name;

    if !profile::preview() && !greets {
        session::listen(news.clone());
    }
    let woke = news.clone();
    resume::listen(move || {
        let _ = woke.unbounded_send(News::Woke);
    });
    let (found, player) = channel::channel();
    if !greets {
        supervisor::spawn("island-lock-media", move || {
            let _ = found.send(media::start(Feed::new("media", songs)));
        });
    }
    let mut player = (!greets).then_some(player);

    loop {
        if app.locked.is_none() {
            watchdog.confirm()?;
        }
        watchdog.arm(Instant::now())?;
        queue
            .dispatch_pending(&mut app)
            .map_err(|error| format!("the Wayland connection failed: {error}"))?;
        if app.locked.is_none() {
            watchdog.confirm()?;
        }
        if app.finished {
            return match app.locked {
                Some(_) => Err(Stopped::refused()),
                None => Ok(()),
            };
        }
        let fresh = std::mem::take(&mut app.new_outputs);
        if !fresh.is_empty() {
            for output in fresh {
                app.open(&qh, output);
            }
            if app.gpu.is_none() && !app.screens.is_empty() {
                app.start_drawing()?;
            }
            app.let_flow();
            app.cover(&qh);
            if app.unlocked.is_some() {
                app.lay_over(&qh);
            }
            app.aims = true;
        }
        let now = Instant::now();
        drain(&mut heard, &mut cx, |news| app.hear(news, now));
        drain(&mut papers, &mut cx, |paper| {
            app.show_wallpaper(&paper, now)
        });
        drain(&mut players, &mut cx, |players| app.play(&players));
        if let Some(Ok(found)) = player.as_ref().map(channel::Receiver::try_recv) {
            app.player = found;
            player = None;
        }
        app.aims |= app.checker.answer(&mut app.shared.entry, &mut cx, now);
        if app.painter.receive(&mut cx) {
            app.touch();
        }
        if let Some(key) = app.keys.repeat(now) {
            app.key(&key, now);
        }
        if app.shared.entry.tick(now) {
            app.aims = true;
        }
        app.mind_safe(now);
        if app.shared.clock.tick(&Local::now(), Some(now)) {
            app.touch();
        }

        let _ = scale_queue.dispatch_pending(&mut scales);
        for (surface, shown) in scales.shown.drain(..) {
            for screen in &mut app.screens {
                if *screen.surface() == surface {
                    screen.beat.shown = Some(shown);
                }
            }
        }
        let mut rescaled = false;
        for (surface, scale) in scales.scales.drain(..) {
            for screen in &mut app.screens {
                if *screen.surface() == surface && screen.scale != scale {
                    screen.scale = scale;
                    rescaled = true;
                    if let Some((gpu, backdrop)) = &app.gpu {
                        screen.fit(gpu, backdrop);
                    }
                }
            }
        }
        if rescaled {
            app.aims = true;
            app.tell_wallpapers();
        }
        for screen in &mut app.screens {
            screen.beat.clock = scales.clock;
            screen.turn.elapse(now);
            if !screen.has_window()
                && screen.size.0 > 0
                && let Some((gpu, backdrop)) = &app.gpu
            {
                screen.fit(gpu, backdrop);
            }
        }
        if app
            .painter
            .reclaim(now, app.gpu.as_mut().map(|(gpu, _)| gpu))
        {
            app.touch();
        }
        for screen in &mut app.screens {
            app.aims |= screen.rises(now);
        }
        // Before anything moves, the first time.
        let left = app.left(now);
        if std::mem::take(&mut app.aims) {
            app.aim(now);
        } else if left {
            break;
        }
        app.sync_cursor();
        let over = app.hand_over();
        app.draw(&qh, presentation.as_ref());
        if over {
            // Unlocked any sooner, the session would show for a moment without the glass.
            if let Some((gpu, _)) = &app.gpu {
                gpu.finish();
            }
            app.unlock()?;
        }
        if app.gpu.as_ref().is_some_and(|(gpu, _)| gpu.lost()) {
            return Err("lost the graphics device".to_owned().into());
        }
        let until = app.next_wake();
        wait_with(
            (&mut queue, &mut app),
            (&mut scale_queue, &mut scales),
            &conn,
            &wake_fd,
            until,
            |idle| watchdog.before_poll(idle, Instant::now()),
            || watchdog.after_poll(Instant::now()),
        )?;
    }

    if let Some(holds) = holds {
        // Holding takes longer than anything here may.
        watchdog.rest()?;
        if let Some((gpu, _)) = &app.gpu {
            gpu.finish();
        }
        conn.roundtrip()
            .map_err(|error| format!("the Wayland connection failed: {error}"))?;
        holds();
        return Ok(());
    }
    app.unlock()?;
    conn.roundtrip()
        .map_err(|error| format!("cannot unlock the screen: {error}"))?;
    Ok(())
}
