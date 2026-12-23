//! Pictures of windows, for a switcher to show: each captured through ext-image-copy-capture on a
//! Wayland connection of the worker driving [`Capturer`]: into images on the GPU the frontend
//! [`share`]s, which it scales as it draws them, or else into shared memory, then made small.
//! Every window is captured as it appears; while watched, each is captured again whenever its
//! content changes, as the compositor holds each capture until it does.

#![forbid(unsafe_code)]

use std::{
    collections::{HashMap, HashSet},
    os::fd::BorrowedFd,
    time::{Duration, Instant},
};

use tracing::{debug, warn};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop,
    event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::WlBuffer,
        wl_registry::WlRegistry,
        wl_shm::{self, WlShm},
        wl_shm_pool::WlShmPool,
    },
};
use wayland_protocols::ext::{
    foreign_toplevel_list::v1::client::{
        ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
        ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
    },
    image_capture_source::v1::client::{
        ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
        ext_image_capture_source_v1::ExtImageCaptureSourceV1,
    },
    image_copy_capture::v1::client::{
        ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1,
        ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
        ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
    },
};

use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1::ZwpLinuxBufferParamsV1, zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
};

use crate::{
    picture::{Frame, Live, Picture},
    share::{
        self, XRGB8888,
        dmabuf::{self, Formats, SharedBuffer},
        frame::{Captured, Pending, Target, Update},
        shm::Buffer,
    },
    wake::{self, Waker},
};

/// Pictures are made no bigger than this, twice what a card shows so they stay sharp at a scale
/// of two.
const SHOT_W: u32 = 472;
const SHOT_H: u32 = 266;
/// Tries again after a capture fails, such as as a window changes size, before waiting for the
/// next time captures are wanted.
const RETRIES: u32 = 3;
/// A window shown live is captured no more often than this, as the compositor copies it whole
/// each time; a card is smooth at it.
const LIVE_EVERY: Duration = Duration::from_micros(16_667);
/// Where in each part of the window a shrunk pixel is averaged from.
const SAMPLES: [(f32, f32); 4] = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];

/// What a turn of the [`Capturer`] brought, each more than the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum News {
    Nothing,
    /// Pictures already handed out show something new, which only has to be drawn again.
    Moved,
    /// Windows came, went or got their first picture, so the [`Shots`] are handed out again.
    Changed,
}

/// The pictures taken, by each window's identifier as [`key`] writes it, and the identifier of
/// each window by its app and title, for a compositor whose identifiers cannot be matched.
#[derive(Clone, Default)]
pub struct Shots {
    pub pictures: HashMap<String, Picture>,
    pub named: HashMap<(String, String), String>,
}

impl Shots {
    pub fn of(&self, id: &str, app: &str, title: &str) -> Option<&Picture> {
        self.pictures.get(&key(id)).or_else(|| {
            let id = self.named.get(&(app.to_owned(), title.to_owned()))?;
            self.pictures.get(id)
        })
    }
}

/// An identifier as compared: hex digits in lower case, without a prefix or leading zeros.
pub fn key(id: &str) -> String {
    let id = id.trim().to_lowercase();
    let id = id.trim_start_matches("0x").trim_start_matches('0');
    id.to_owned()
}

/// What was captured, made no bigger than a shot by averaging a few points of each part it
/// stands for, blue first as shared memory has it, and its size.
fn shrink(buffer: &mut Buffer) -> (Vec<u8>, (u32, u32)) {
    let (width, height) = buffer.size();
    let source = buffer.pixels();
    let scale = (SHOT_W as f32 / width as f32)
        .min(SHOT_H as f32 / height as f32)
        .min(1.0);
    let fit_w = ((width as f32 * scale).round() as u32).clamp(1, SHOT_W);
    let fit_h = ((height as f32 * scale).round() as u32).clamp(1, SHOT_H);
    let (step_x, step_y) = (width as f32 / fit_w as f32, height as f32 / fit_h as f32);
    let mut pixels = vec![0_u8; (fit_w * fit_h * 4) as usize];
    for fit_y in 0..fit_h {
        for fit_x in 0..fit_w {
            let mut sum = [0_u32; 4];
            for (dx, dy) in SAMPLES {
                let x = (((fit_x as f32 + dx) * step_x) as u32).min(width - 1);
                let y = (((fit_y as f32 + dy) * step_y) as u32).min(height - 1);
                let at = ((y * width + x) * 4) as usize;
                for (total, byte) in sum.iter_mut().zip(&source[at..at + 4]) {
                    *total += u32::from(*byte);
                }
            }
            let pixel = sum.map(|total| (total / SAMPLES.len() as u32) as u8);
            let at = ((fit_y * fit_w + fit_x) * 4) as usize;
            pixels[at..at + 4].copy_from_slice(&pixel);
        }
    }
    (pixels, (fit_w, fit_h))
}

fn pick_free_slot(free: [bool; 2], last: usize) -> Option<usize> {
    [1 - last, last].into_iter().find(|&index| free[index])
}

/// The missing slot belongs to the pending frame until the compositor returns it.
struct Shared2 {
    slots: [Option<SharedBuffer>; 2],
    fourcc: u32,
    generation: u64,
    writing: usize,
}

fn shared_fits(
    slot_size: (u32, u32),
    slot_modifiers: [u64; 2],
    slot_generations: [u64; 2],
    slot_fourcc: u32,
    any_poisoned: bool,
    size: (u32, u32),
    generation: u64,
    formats: &Formats,
) -> bool {
    slot_generations
        .iter()
        .all(|&slot_gen| slot_gen == generation)
        && slot_size == size
        && !any_poisoned
        && formats.iter().any(|(fourcc, modifiers)| {
            *fourcc == slot_fourcc
                && slot_modifiers
                    .iter()
                    .all(|modifier| modifiers.contains(modifier))
        })
}

fn should_skip_undamaged(
    damaged: bool,
    has_picture: bool,
    named: bool,
    published_generation: u64,
    current_generation: u64,
) -> bool {
    !damaged && has_picture && named && published_generation == current_generation
}

fn frame_news(had_picture: bool, generation_changed: bool) -> News {
    if !had_picture || generation_changed {
        News::Changed
    } else {
        News::Moved
    }
}

enum TargetBuffer {
    Ready(Target),
    Busy,
    None,
}

#[derive(Default)]
struct Session {
    session: Option<ExtImageCopyCaptureSessionV1>,
    source: Option<ExtImageCaptureSourceV1>,
    size: Option<(u32, u32)>,
    formats: Vec<wl_shm::Format>,
    /// Formats of the batch of constraints still arriving; they take over at its end.
    arriving: Vec<wl_shm::Format>,
    /// The DRM formats it captures into on the GPU, each with the layouts it takes.
    shared_formats: Formats,
    arriving_shared: Formats,
    ready: bool,
    frame: Option<Pending>,
    /// When the frame was asked for, which paces the next.
    asked: Option<Instant>,
    lease_poll_at: Option<Instant>,
    /// The compositor said the frame differs from the one before.
    damaged: bool,
    buffer: Option<Buffer>,
    shared: Option<Shared2>,
    /// Images on the GPU could not be made for it, so it is captured into shared memory.
    unshared: bool,
}

impl Session {
    /// The buffer to capture into next at `size`: the next of its images on the GPU, made as
    /// needed, or else its shared memory.
    fn target(
        &mut self,
        dmabuf: Option<&ZwpLinuxDmabufV1>,
        shm: &WlShm,
        size: (u32, u32),
        handle: &QueueHandle<Capture>,
        wake: &Waker,
    ) -> TargetBuffer {
        if let Some(dmabuf) = dmabuf
            && !self.unshared
            && share::can_make()
        {
            let generation = share::generation();
            let fits = self.shared.as_ref().is_some_and(|shared| {
                let [Some(a), Some(b)] = &shared.slots else {
                    return false;
                };
                shared_fits(
                    a.size(),
                    [a.modifier(), b.modifier()],
                    [a.generation(), b.generation()],
                    shared.fourcc,
                    a.is_poisoned() || b.is_poisoned(),
                    size,
                    generation,
                    &self.shared_formats,
                )
            });
            if !fits {
                let mut usable = dmabuf::usable(&self.shared_formats);
                self.shared = usable.find_map(|(fourcc, modifiers)| {
                    let slots =
                        SharedBuffer::new_pair(dmabuf, size, fourcc, modifiers, handle, wake)?;
                    Some(Shared2 {
                        generation: slots[0].generation(),
                        slots: slots.map(Some),
                        fourcc,
                        writing: 1,
                    })
                });
                self.unshared = self.shared.is_none();
            }
            if let Some(shared) = &mut self.shared {
                let free = shared
                    .slots
                    .each_ref()
                    .map(|slot| slot.as_ref().is_some_and(SharedBuffer::is_free));
                let Some(slot) = pick_free_slot(free, shared.writing) else {
                    return TargetBuffer::Busy;
                };
                shared.writing = slot;
                let buffer = shared.slots[slot].take().expect("selected a free buffer");
                return TargetBuffer::Ready(Target::Shared(buffer));
            }
        }
        let Some(format) = [wl_shm::Format::Xrgb8888, wl_shm::Format::Argb8888]
            .into_iter()
            .find(|format| self.formats.contains(format))
        else {
            return TargetBuffer::None;
        };
        let reused = match self.buffer.take() {
            Some(buffer) if buffer.size() == size && buffer.format() == format => Some(buffer),
            _ => Buffer::new(shm, size, format, handle),
        };
        match reused {
            Some(buffer) => TargetBuffer::Ready(Target::Mapped(buffer)),
            None => TargetBuffer::None,
        }
    }

    fn end(&mut self) {
        self.frame = None;
        self.buffer = None;
        self.shared = None;
        self.lease_poll_at = None;
        if let Some(session) = self.session.take() {
            session.destroy();
        }
        if let Some(source) = self.source.take() {
            source.destroy();
        }
        self.ready = false;
    }

    fn reset(&mut self) {
        self.end();
        self.size = None;
        self.formats.clear();
        self.arriving.clear();
        self.shared_formats.clear();
        self.arriving_shared.clear();
        self.asked = None;
        self.damaged = false;
        self.unshared = false;
    }
}

struct Toplevel {
    handle: ExtForeignToplevelHandleV1,
    id: String,
    app: String,
    title: String,
    known: bool,
    session: Session,
    published_generation: u64,
    /// A capture is due as soon as one can be made.
    due: bool,
    /// Captures failed in a row, such as as the window changed size.
    retries: u32,
}

struct Capture {
    shm: WlShm,
    dmabuf: Option<ZwpLinuxDmabufV1>,
    sources: ExtForeignToplevelImageCaptureSourceManagerV1,
    copies: ExtImageCopyCaptureManagerV1,
    toplevels: Vec<Toplevel>,
    shots: Shots,
    /// What the turn so far brought.
    news: News,
    /// Someone watches, so each window is captured again as its content changes.
    live: bool,
    generation: u64,
    /// The windows kept live while watched, by [`key`]; all of them when none are named.
    wanted: Option<HashSet<String>>,
    wake: Waker,
}

impl Capture {
    fn wants(&self, id: &str) -> bool {
        self.live
            && self
                .wanted
                .as_ref()
                .is_none_or(|wanted| wanted.contains(id))
    }

    fn toplevel(&mut self, handle: &ExtForeignToplevelHandleV1) -> Option<&mut Toplevel> {
        self.toplevels
            .iter_mut()
            .find(|toplevel| toplevel.handle == *handle)
    }

    fn by_key(&mut self, id: &str) -> Option<&mut Toplevel> {
        self.toplevels.iter_mut().find(|toplevel| toplevel.id == id)
    }

    /// When the next capture paced by [`LIVE_EVERY`] comes due, if one waits for that.
    fn next_due(&self) -> Option<Instant> {
        self.toplevels
            .iter()
            .filter(|toplevel| toplevel.due && toplevel.session.frame.is_none())
            .filter_map(|toplevel| {
                toplevel
                    .session
                    .lease_poll_at
                    .or_else(|| toplevel.session.asked.map(|asked| asked + LIVE_EVERY))
            })
            .min()
    }

    /// Starts a capture of every window due one, no sooner than [`LIVE_EVERY`] after its last.
    fn start(&mut self, handle: &QueueHandle<Self>) {
        share::poll();
        let now = Instant::now();
        let Self {
            toplevels,
            shm,
            dmabuf,
            sources,
            copies,
            wake,
            ..
        } = self;
        for toplevel in toplevels {
            if !toplevel.known || !toplevel.due || toplevel.session.frame.is_some() {
                continue;
            }
            if toplevel
                .session
                .asked
                .is_some_and(|asked| now < asked + LIVE_EVERY)
            {
                continue;
            }
            let state = &mut toplevel.session;
            let Some(session) = state.session.clone() else {
                let source = sources.create_source(&toplevel.handle, handle, ());
                let session =
                    copies.create_session(&source, Options::empty(), handle, toplevel.id.clone());
                state.source = Some(source);
                state.session = Some(session);
                continue;
            };
            let (true, Some(size)) = (state.ready, state.size) else {
                continue;
            };
            state.lease_poll_at = None;
            match state.target(dmabuf.as_ref(), shm, size, handle, wake) {
                TargetBuffer::Ready(target) => {
                    state.frame = Pending::start(target, &session, handle, toplevel.id.clone());
                    if state.frame.is_none() {
                        state.reset();
                        state.unshared = true;
                        continue;
                    }
                }
                TargetBuffer::Busy => {
                    state.lease_poll_at = Some(now + LIVE_EVERY);
                    continue;
                }
                TargetBuffer::None => {
                    debug!(window = toplevel.id, "nothing to capture into");
                    toplevel.due = false;
                    continue;
                }
            }
            state.asked = Some(now);
            state.damaged = false;
            toplevel.due = false;
        }
    }

    fn taken(&mut self, id: &str, captured: Captured) {
        let wants = self.wants(id);
        let Self {
            toplevels,
            shots,
            live,
            news,
            ..
        } = self;
        let Some(toplevel) = toplevels.iter_mut().find(|toplevel| toplevel.id == id) else {
            return;
        };
        toplevel.retries = 0;
        toplevel.due = wants;
        if !*live {
            toplevel.session.buffer = None;
        }
        let named = shots
            .named
            .get(&(toplevel.app.clone(), toplevel.title.clone()))
            .is_some_and(|named| named == id);
        let current_generation = share::generation();
        if should_skip_undamaged(
            toplevel.session.damaged,
            shots.pictures.contains_key(id),
            named,
            toplevel.published_generation,
            current_generation,
        ) {
            if !*live {
                toplevel.session.shared = None;
                return;
            }
            match captured {
                Captured::Mapped(buffer) => toplevel.session.buffer = Some(buffer),
                Captured::Shared(written) => {
                    let shared = toplevel
                        .session
                        .shared
                        .as_mut()
                        .expect("active capture pair");
                    shared.slots[shared.writing] = Some(written.recycle());
                }
            }
            return;
        }
        let (frame, frame_generation) = match captured {
            Captured::Shared(written) => {
                let shared = toplevel
                    .session
                    .shared
                    .as_mut()
                    .expect("active capture pair");
                if shared.generation != current_generation {
                    toplevel.session.reset();
                    toplevel.due = true;
                    return;
                }
                let generation = shared.generation;
                let opaque = shared.fourcc == XRGB8888;
                let size = written.size();
                let imported = if *live {
                    written.acquire().map(|(image, buffer)| {
                        shared.slots[shared.writing] = Some(buffer);
                        image
                    })
                } else {
                    // Watching can stop while this frame is in flight. Only the image survives.
                    toplevel.session.shared = None;
                    written.import_once()
                };
                let image = match imported {
                    Ok(image) => image,
                    Err(error) => {
                        warn!(window = id, "cannot use captured window image: {error}");
                        toplevel.session.reset();
                        toplevel.session.unshared = true;
                        toplevel.due = true;
                        return;
                    }
                };
                (
                    Frame {
                        image,
                        size,
                        opaque,
                    },
                    generation,
                )
            }
            Captured::Mapped(mut buffer) => {
                let (pixels, size) = shrink(&mut buffer);
                let opaque = buffer.format() == wl_shm::Format::Xrgb8888;
                if *live {
                    toplevel.session.buffer = Some(buffer);
                }
                let Some((image, upload_generation)) = share::upload(size, &pixels) else {
                    return;
                };
                (
                    Frame {
                        image,
                        size,
                        opaque,
                    },
                    upload_generation,
                )
            }
        };
        let generation_changed = toplevel.published_generation != frame_generation;
        toplevel.published_generation = frame_generation;
        if frame_generation != share::generation() {
            toplevel.due = true;
        }
        let had_picture = if let Some(Picture::Live(shown)) = shots.pictures.get(id) {
            shown.show(frame);
            true
        } else {
            shots
                .pictures
                .insert(id.to_owned(), Picture::Live(Live::new(frame)));
            false
        };
        *news = (*news).max(frame_news(had_picture, generation_changed));
        if !named {
            let name = (toplevel.app.clone(), toplevel.title.clone());
            shots.named.retain(|_, known| known != id);
            if shots.named.insert(name, id.to_owned()).is_none() {
                *news = News::Changed;
            }
        }
    }

    fn failed(&mut self, id: &str) {
        let Some(toplevel) = self.by_key(id) else {
            return;
        };
        toplevel.session.buffer = None;
        toplevel.session.shared = None;
        toplevel.session.lease_poll_at = None;
        toplevel.due = toplevel.retries < RETRIES;
        toplevel.retries += 1;
    }

    fn forget(&mut self, handle: &ExtForeignToplevelHandleV1) {
        let Some(index) = self
            .toplevels
            .iter()
            .position(|toplevel| toplevel.handle == *handle)
        else {
            return;
        };
        let mut toplevel = self.toplevels.remove(index);
        toplevel.session.end();
        toplevel.handle.destroy();
        self.shots.pictures.remove(&toplevel.id);
        self.shots.named.retain(|_, id| *id != toplevel.id);
        self.news = News::Changed;
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Capture {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Capture: ignore WlShm);
delegate_noop!(Capture: ignore WlShmPool);
delegate_noop!(Capture: ignore WlBuffer);
delegate_noop!(Capture: ignore ZwpLinuxDmabufV1);
delegate_noop!(Capture: ignore ZwpLinuxBufferParamsV1);
delegate_noop!(Capture: ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(Capture: ExtImageCaptureSourceV1);
delegate_noop!(Capture: ExtImageCopyCaptureManagerV1);

impl Dispatch<ExtForeignToplevelListV1, ()> for Capture {
    fn event(
        capture: &mut Self,
        _: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event {
            capture.toplevels.push(Toplevel {
                handle: toplevel,
                id: String::new(),
                app: String::new(),
                title: String::new(),
                known: false,
                session: Session::default(),
                published_generation: 0,
                due: true,
                retries: 0,
            });
        }
    }

    event_created_child!(Capture, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for Capture {
    fn event(
        capture: &mut Self,
        handle: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_handle_v1::Event::Closed = event {
            capture.forget(handle);
            return;
        }
        let Some(toplevel) = capture.toplevel(handle) else {
            return;
        };
        let mut first = false;
        match event {
            ext_foreign_toplevel_handle_v1::Event::Identifier { identifier } => {
                toplevel.id = key(&identifier);
            }
            ext_foreign_toplevel_handle_v1::Event::AppId { app_id } => toplevel.app = app_id,
            ext_foreign_toplevel_handle_v1::Event::Title { title } => toplevel.title = title,
            ext_foreign_toplevel_handle_v1::Event::Done => {
                first = !toplevel.known;
                toplevel.known = true;
            }
            _ => {}
        }
        if first {
            capture.news = News::Changed;
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, String> for Capture {
    fn event(
        capture: &mut Self,
        proxy: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        id: &String,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let wanted = capture.wants(id) || !capture.shots.pictures.contains_key(id.as_str());
        let Some(toplevel) = capture.by_key(id) else {
            return;
        };
        if toplevel.session.session.as_ref() != Some(proxy) {
            return;
        }
        let session = &mut toplevel.session;
        match event {
            ext_image_copy_capture_session_v1::Event::BufferSize { width, height } => {
                session.size = Some((width, height));
            }
            ext_image_copy_capture_session_v1::Event::ShmFormat { format } => match format {
                WEnum::Value(format) => session.arriving.push(format),
                WEnum::Unknown(code) => debug!(window = id, code, "an shm format island lacks"),
            },
            ext_image_copy_capture_session_v1::Event::DmabufFormat { format, modifiers } => {
                let modifiers = dmabuf::modifiers(&modifiers);
                session.arriving_shared.push((format, modifiers));
            }
            ext_image_copy_capture_session_v1::Event::Done => {
                session.formats = std::mem::take(&mut session.arriving);
                session.shared_formats = std::mem::take(&mut session.arriving_shared);
                session.ready = true;
                toplevel.retries = 0;
                toplevel.due |= wanted;
            }
            ext_image_copy_capture_session_v1::Event::Stopped => {
                debug!(window = id, "capture stopped");
                session.end();
                toplevel.due = false;
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, String> for Capture {
    fn event(
        capture: &mut Self,
        proxy: &ExtImageCopyCaptureFrameV1,
        event: <ExtImageCopyCaptureFrameV1 as Proxy>::Event,
        id: &String,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(toplevel) = capture.by_key(id) else {
            return;
        };
        match Pending::event(&mut toplevel.session.frame, proxy, event) {
            Some(Update::Damage) => toplevel.session.damaged = true,
            Some(Update::Ready(captured)) => capture.taken(id, captured),
            Some(Update::Failed) => capture.failed(id),
            _ => {}
        }
    }
}

fn lost(error: &dyn std::fmt::Display) -> String {
    format!("lost the Wayland connection: {error}")
}

/// Captures windows on a Wayland connection of its own, driven by one worker: it takes a turn
/// whenever [`Capturer::wait`] returns.
pub struct Capturer {
    connection: Connection,
    queue: EventQueue<Capture>,
    handle: QueueHandle<Capture>,
    capture: Capture,
}

impl Capturer {
    pub fn connect(wake: Waker) -> Result<Self, String> {
        let connection = Connection::connect_to_env()
            .map_err(|error| format!("cannot connect to Wayland: {error}"))?;
        let (globals, queue) =
            registry_queue_init::<Capture>(&connection).map_err(|error| error.to_string())?;
        let handle = queue.handle();
        let missing = |what: &str| format!("the compositor does not offer {what}");
        let shm: WlShm = globals
            .bind(&handle, 1..=1, ())
            .map_err(|_| missing("wl_shm"))?;
        let dmabuf = globals.bind(&handle, 3..=5, ()).ok();
        let sources: ExtForeignToplevelImageCaptureSourceManagerV1 = globals
            .bind(&handle, 1..=1, ())
            .map_err(|_| missing("ext-foreign-toplevel-image-capture-source"))?;
        let copies: ExtImageCopyCaptureManagerV1 = globals
            .bind(&handle, 1..=1, ())
            .map_err(|_| missing("ext-image-copy-capture"))?;
        let _list: ExtForeignToplevelListV1 = globals
            .bind(&handle, 1..=1, ())
            .map_err(|_| missing("ext-foreign-toplevel-list"))?;
        Ok(Self {
            connection,
            queue,
            handle,
            capture: Capture {
                shm,
                dmabuf,
                sources,
                copies,
                toplevels: Vec::new(),
                shots: Shots::default(),
                news: News::Nothing,
                live: false,
                generation: 0,
                wanted: None,
                wake,
            },
        })
    }

    /// Watched, every window is captured now and again each time its content changes; not, each
    /// is captured only as it appears, and lets go of its images on the GPU but the one shown, and
    /// of its full-size shared memory.
    pub fn watch(&mut self, watched: bool) {
        if watched == self.capture.live {
            return;
        }
        for toplevel in &mut self.capture.toplevels {
            if watched {
                toplevel.due = true;
                toplevel.retries = 0;
            } else if toplevel.session.frame.is_none() {
                toplevel.session.shared = None;
                toplevel.session.buffer = None;
            }
        }
        self.capture.live = watched;
    }

    /// Only the windows of these identifiers are kept live while watched; all of them for none.
    pub fn want(&mut self, ids: Option<&[String]>) {
        let wanted: Option<HashSet<String>> = ids.map(|ids| ids.iter().map(|id| key(id)).collect());
        if wanted == self.capture.wanted {
            return;
        }
        self.capture.wanted = wanted;
        let capture = &mut self.capture;
        for at in 0..capture.toplevels.len() {
            if capture.wants(&capture.toplevels[at].id) {
                capture.toplevels[at].due = true;
            }
        }
    }

    pub fn shots(&self) -> &Shots {
        &self.capture.shots
    }

    /// The apps of the windows it knows, as the compositor names them.
    pub fn apps(&self) -> impl Iterator<Item = &str> {
        self.capture
            .toplevels
            .iter()
            .filter(|toplevel| toplevel.known)
            .map(|toplevel| toplevel.app.as_str())
    }

    fn sync_generation(&mut self) {
        let generation = share::generation();
        if generation != self.capture.generation && share::can_make() {
            self.capture.generation = generation;
            for toplevel in &mut self.capture.toplevels {
                toplevel.session.reset();
                toplevel.retries = 0;
                toplevel.due = true;
            }
        }
    }

    /// Handles what arrived and starts the captures due.
    pub fn turn(&mut self) -> Result<News, String> {
        self.sync_generation();
        self.queue
            .dispatch_pending(&mut self.capture)
            .map_err(|error| lost(&error))?;
        self.sync_generation();
        self.capture.start(&self.handle);
        self.connection.flush().map_err(|error| lost(&error))?;
        let news = std::mem::replace(&mut self.capture.news, News::Nothing);
        Ok(news)
    }

    /// Sleeps until the compositor sends something, `wake` can be read or a paced capture comes
    /// due; whether `wake` can.
    pub fn wait(&mut self, wake: BorrowedFd<'_>) -> Result<bool, String> {
        let Some(read) = self.queue.prepare_read() else {
            return Ok(false);
        };
        wake::wait(read, wake, self.capture.next_due()).map_err(|error| lost(&error))
    }
}

#[cfg(test)]
#[path = "capture_test.rs"]
mod tests;
