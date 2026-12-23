//! The lock for when the real one cannot run: no graphics card, bar, wallpaper or animation, only a
//! field on a dark screen. What it leaves out cannot keep the screen from being locked.

use std::{
    sync::Arc,
    task::{Context, Waker},
    time::Instant,
};

use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_registry,
    output::{OutputHandler, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers, RepeatInfo},
    },
    session_lock::{
        SessionLock, SessionLockHandler, SessionLockState, SessionLockSurface,
        SessionLockSurfaceConfigure,
    },
};
use tracing::{info, warn};
use wayland_client::{
    Connection, QueueHandle, delegate_noop,
    globals::registry_queue_init,
    protocol::{
        wl_buffer::WlBuffer,
        wl_keyboard, wl_output, wl_seat,
        wl_shm::{self, WlShm},
        wl_shm_pool::WlShmPool,
        wl_surface,
    },
};

use super::{
    auth::Checker,
    entry::{Entry, Phase},
    keyboard::{Keyboard, Keystroke},
    news::News,
    run::Stopped,
    session,
    sketch::{self, Letters, Shown},
    watchdog::Watchdog,
};
use crate::{
    gpu::{Scales, Woken, drain, wait_with, wipe_event},
    picture, profile,
    share::shm::{Attached, Buffer},
};

/// Takes what the compositor says about buffers, which is of no interest here.
struct Paper;

delegate_noop!(Paper: ignore WlShm);
delegate_noop!(Paper: ignore WlShmPool);
delegate_noop!(Paper: ignore WlBuffer);

struct Sheet {
    output: wl_output::WlOutput,
    surface: wl_surface::WlSurface,
    _lock: SessionLockSurface,
    size: (u32, u32),
    scale: i32,
    /// What is on screen and what was before, which the compositor may not be done with.
    buffers: [Option<Attached>; 2],
    dirty: bool,
}

impl Sheet {
    fn draw(
        &mut self,
        (shm, paper): (&WlShm, &QueueHandle<Paper>),
        shown: &Shown,
        letters: &mut Option<Letters>,
    ) {
        let scale = self.scale.max(1) as u32;
        let size = (self.size.0 * scale, self.size.1 * scale);
        let Some(mut pixmap) = sketch::draw(size, shown, letters) else {
            return;
        };
        let Some(mut buffer) = Buffer::new(shm, size, wl_shm::Format::Xrgb8888, paper) else {
            warn!("no shared memory to draw the lock in");
            return;
        };
        picture::swap_red_blue(pixmap.data_mut());
        buffer.pixels_mut().copy_from_slice(pixmap.data());
        self.surface.set_buffer_scale(scale as i32);
        let attached = buffer.attach(&self.surface);
        self.surface
            .damage_buffer(0, 0, size.0 as i32, size.1 as i32);
        self.surface.commit();
        self.buffers.swap(0, 1);
        self.buffers[0] = Some(attached);
        self.dirty = false;
    }
}

struct Plain {
    registry_state: RegistryState,
    output_state: OutputState,
    seat_state: SeatState,
    compositor: CompositorState,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    keys: Keyboard,
    lock: Option<SessionLock>,
    locked: Option<Box<dyn FnOnce()>>,
    finished: bool,
    sheets: Vec<Sheet>,
    entry: Entry,
    checker: Checker,
}

impl Plain {
    fn cover(&mut self, qh: &QueueHandle<Self>) {
        let Some(lock) = &self.lock else {
            return;
        };
        for output in self.output_state.outputs() {
            if self.sheets.iter().any(|sheet| sheet.output == output) {
                continue;
            }
            let surface = self.compositor.create_surface(qh);
            let role = lock.create_lock_surface(surface.clone(), &output, qh);
            let info = self.output_state.info(&output);
            self.sheets.push(Sheet {
                surface,
                _lock: role,
                size: (0, 0),
                scale: info.map_or(1, |info| info.scale_factor),
                buffers: [None, None],
                dirty: false,
                output,
            });
        }
    }

    fn touch(&mut self) {
        for sheet in &mut self.sheets {
            sheet.dirty = true;
        }
    }

    fn key(&mut self, key: &Keystroke, now: Instant) {
        if self.checker.key(&mut self.entry, key, now) {
            self.touch();
        }
    }

    fn shown(&self, now: Instant) -> Shown {
        Shown {
            phase: self.entry.phase,
            dots: self.entry.count(),
            says: self.entry.says(now),
        }
    }
}

impl SessionLockHandler for Plain {
    fn locked(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
        info!("the screen is locked, plainly");
        if let Some(locked) = self.locked.take() {
            locked();
        }
    }

    fn finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: SessionLock) {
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
        for sheet in &mut self.sheets {
            if sheet.surface == *surface.wl_surface() {
                sheet.size = configure.new_size;
                sheet.dirty = true;
            }
        }
    }
}

impl CompositorHandler for Plain {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        scale: i32,
    ) {
        for sheet in &mut self.sheets {
            if sheet.surface == *surface && sheet.scale != scale {
                sheet.scale = scale;
                sheet.dirty = true;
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

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}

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

impl OutputHandler for Plain {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }

    fn new_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, _: wl_output::WlOutput) {
        self.cover(qh);
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}

    fn output_destroyed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        output: wl_output::WlOutput,
    ) {
        self.sheets.retain(|sheet| sheet.output != output);
    }
}

impl SeatHandler for Plain {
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
        if capability == Capability::Keyboard
            && let Some(keyboard) = self.keyboard.take()
        {
            keyboard.release();
            self.keys.let_go();
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for Plain {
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
        if self.entry.caps != modifiers.caps_lock {
            self.entry.caps = modifiers.caps_lock;
            self.touch();
        }
    }
}

delegate_registry!(Plain);

impl ProvidesRegistryState for Plain {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState, SeatState];
}

smithay_client_toolkit::delegate_dispatch2!(Plain);

/// Locks the screen and runs until it is unlocked, as a login screen where it `greets`.
pub fn run(
    locked: Box<dyn FnOnce()>,
    unlocked: Box<dyn FnOnce()>,
    checker: Checker,
    mut watchdog: Watchdog,
    greets: bool,
) -> Result<(), Stopped> {
    let conn =
        Connection::connect_to_env().map_err(|error| format!("no Wayland display: {error}"))?;
    let (globals, mut queue) =
        registry_queue_init(&conn).map_err(|error| format!("no Wayland globals: {error}"))?;
    let qh = queue.handle();
    let mut papers = conn.new_event_queue::<Paper>();
    let paper = papers.handle();
    let shm: WlShm = globals
        .bind(&paper, 1..=1, ())
        .map_err(|error| format!("no shared memory: {error}"))?;
    let mut scale_queue = conn.new_event_queue::<Scales>();
    let wake = Arc::new(Woken::new()?);
    let wake_fd = wake.fd()?;
    let waker = Waker::from(wake);
    let mut cx = Context::from_waker(&waker);
    let (news, mut heard): (_, UnboundedReceiver<News>) = unbounded();
    let mut app = Plain {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        seat_state: SeatState::new(&globals, &qh),
        compositor: CompositorState::bind(&globals, &qh)
            .map_err(|error| format!("no Wayland compositor: {error}"))?,
        keyboard: None,
        keys: Keyboard::default(),
        lock: None,
        locked: Some(locked),
        finished: false,
        sheets: Vec::new(),
        entry: Entry::new(Instant::now(), std::time::Duration::ZERO),
        checker,
    };
    let lock = SessionLockState::new(&globals, &qh)
        .lock(&qh)
        .map_err(|error| Stopped::Refused(format!("the compositor cannot lock: {error}")))?;
    app.lock = Some(lock);
    for _ in 0..2 {
        queue
            .roundtrip(&mut app)
            .map_err(|error| format!("the Wayland connection failed: {error}"))?;
    }
    if app.locked.is_none() {
        watchdog.confirm()?;
    }
    app.cover(&qh);
    if !greets && !profile::preview() {
        session::listen(news);
    }

    let mut letters = None;
    let mut lettered = false;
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
        let _ = papers.dispatch_pending(&mut Paper);
        if app.finished {
            return match app.locked {
                Some(_) => Err(Stopped::refused()),
                None => Ok(()),
            };
        }
        let now = Instant::now();
        drain(&mut heard, &mut cx, |news| {
            if matches!(news, News::Unlock) {
                app.entry.leave(now);
            }
        });
        if app.checker.answer(&mut app.entry, &mut cx, now) {
            app.touch();
        }
        if let Some(key) = app.keys.repeat(now) {
            app.key(&key, now);
        }
        let lock = app.lock.as_ref().filter(|lock| lock.is_locked());
        if matches!(app.entry.phase, Phase::Leaving | Phase::Open)
            && let Some(lock) = lock
        {
            lock.unlock();
            conn.roundtrip()
                .map_err(|error| format!("cannot unlock the screen: {error}"))?;
            info!("the screen is unlocked");
            unlocked();
            return Ok(());
        }
        // Only once the screen is locked, as fonts take a while to find.
        if app.locked.is_none() && !lettered {
            lettered = true;
            letters = Letters::new();
            app.touch();
        }
        let shown = app.shown(now);
        for sheet in &mut app.sheets {
            if sheet.dirty && sheet.size.0 > 0 && sheet.size.1 > 0 {
                sheet.draw((&shm, &paper), &shown, &mut letters);
            }
        }
        let until = app.keys.next();
        wait_with(
            (&mut queue, &mut app),
            (&mut scale_queue, &mut Scales::default()),
            &conn,
            &wake_fd,
            until,
            |idle| watchdog.before_poll(idle, Instant::now()),
            || watchdog.after_poll(Instant::now()),
        )?;
    }
}
