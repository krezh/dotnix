//! Each screen as it was right before the lock came over it. The compositor copies it on the
//! graphics card where it can: reading it into memory holds up every screen until all the card is
//! doing is done, which shows as a stutter.

#![forbid(unsafe_code)]

use std::{
    os::fd::AsFd,
    time::{Duration, Instant},
};

use tracing::{debug, warn};
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child,
    globals::GlobalList,
    protocol::{
        wl_buffer::WlBuffer,
        wl_output::WlOutput,
        wl_shm::{self, WlShm},
        wl_shm_pool::WlShmPool,
    },
};
use wayland_protocols::ext::{
    image_capture_source::v1::client::{
        ext_image_capture_source_v1::ExtImageCaptureSourceV1,
        ext_output_image_capture_source_manager_v1::ExtOutputImageCaptureSourceManagerV1,
    },
    image_copy_capture::v1::client::{
        ext_image_copy_capture_frame_v1::ExtImageCopyCaptureFrameV1,
        ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
        ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
    },
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1::{self, ZwpLinuxBufferParamsV1},
    zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
};

use crate::{
    share::{
        self, Image,
        dmabuf::{self, Formats, Offer},
        frame::{Captured, Pending, Target, Update},
        shm::Buffer,
    },
    wake,
};

/// Locking waits no longer than this for the screens.
const PATIENCE: Duration = Duration::from_millis(500);

/// A screen as it was.
pub struct Shot {
    pub size: (u32, u32),
    pub pixels: Pixels,
    /// When it looked like that, by the machine's monotonic clock.
    pub at: Option<Duration>,
}

pub enum Pixels {
    /// On the graphics card already.
    Shared(Image),
    /// In memory, blue first.
    Mapped(Buffer),
}

#[derive(Default)]
struct Taking {
    size: Option<(u32, u32)>,
    formats: Vec<wl_shm::Format>,
    shared_formats: Formats,
    ready: bool,
    /// It could not be copied on the graphics card, so it goes through memory.
    unshared: bool,
    offer: Option<Offer>,
    target: Option<Target>,
    frame: Option<Pending>,
    captured: Option<Captured>,
    at: Option<Duration>,
    over: bool,
}

fn discard_stale<T>(
    pending: &mut Option<T>,
    size: (u32, u32),
    size_of: impl FnOnce(&T) -> (u32, u32),
) {
    pending.take_if(|target| size_of(target) != size);
}

impl Taking {
    /// The copy did not work out: tried again through memory, if that was not it already.
    fn failed(&mut self, shared: bool) {
        self.at = None;
        if shared {
            self.unshared = true;
        } else {
            self.over = true;
        }
    }

    /// Finds something to copy it into.
    fn aim(
        &mut self,
        shm: &WlShm,
        dmabuf: Option<&ZwpLinuxDmabufV1>,
        index: usize,
        handle: &QueueHandle<Shots>,
    ) {
        let Some(size) = self.size else {
            self.over = true;
            return;
        };
        if let Some(dmabuf) = dmabuf.filter(|_| !self.unshared) {
            self.offer = dmabuf::usable(&self.shared_formats).find_map(|(fourcc, modifiers)| {
                let shared = share::make(size, fourcc, modifiers)?;
                Offer::new(dmabuf, handle, index, shared, fourcc)
            });
            if self.offer.is_some() {
                return;
            }
            self.unshared = true;
        }
        let made = [wl_shm::Format::Xrgb8888, wl_shm::Format::Argb8888]
            .into_iter()
            .find(|format| self.formats.contains(format))
            .and_then(|format| Buffer::new(shm, size, format, handle));
        match made {
            Some(buffer) => self.target = Some(Target::Mapped(buffer)),
            None => self.over = true,
        }
    }

    fn shot(self) -> Option<Shot> {
        let (size, pixels) = match self.captured? {
            Captured::Shared(written) => {
                let size = written.size();
                match written.import_once() {
                    Ok(image) => (size, Pixels::Shared(image)),
                    Err(error) => {
                        warn!("cannot use captured screen on the graphics card: {error}");
                        return None;
                    }
                }
            }
            Captured::Mapped(buffer) => (buffer.size(), Pixels::Mapped(buffer)),
        };
        Some(Shot {
            size,
            pixels,
            at: self.at,
        })
    }
}

struct Shots {
    taking: Vec<Taking>,
}

delegate_noop!(Shots: ignore WlShm);
delegate_noop!(Shots: ignore WlShmPool);
delegate_noop!(Shots: ignore WlBuffer);
delegate_noop!(Shots: ignore ZwpLinuxDmabufV1);
delegate_noop!(Shots: ExtOutputImageCaptureSourceManagerV1);
delegate_noop!(Shots: ExtImageCaptureSourceV1);
delegate_noop!(Shots: ExtImageCopyCaptureManagerV1);

impl Dispatch<ZwpLinuxBufferParamsV1, usize> for Shots {
    fn event(
        shots: &mut Self,
        params: &ZwpLinuxBufferParamsV1,
        event: zwp_linux_buffer_params_v1::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let taking = &mut shots.taking[*index];
        match Offer::event(&mut taking.offer, params, event, taking.size) {
            Some(Ok(buffer)) => taking.target = Some(Target::Shared(buffer)),
            Some(Err(())) => {
                debug!("the compositor takes no image on the graphics card");
                taking.failed(true);
            }
            None => {}
        }
    }

    event_created_child!(Shots, ZwpLinuxBufferParamsV1, [
        zwp_linux_buffer_params_v1::EVT_CREATED_OPCODE => (WlBuffer, ()),
    ]);
}

impl Dispatch<ExtImageCopyCaptureSessionV1, usize> for Shots {
    fn event(
        shots: &mut Self,
        _: &ExtImageCopyCaptureSessionV1,
        event: <ExtImageCopyCaptureSessionV1 as Proxy>::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_session_v1::Event;
        let taking = &mut shots.taking[*index];
        match event {
            Event::BufferSize { width, height } => {
                let next = (width, height);
                taking.size = Some(next);
                discard_stale(&mut taking.offer, next, Offer::size);
                discard_stale(&mut taking.target, next, Target::size);
            }
            Event::ShmFormat {
                format: WEnum::Value(format),
            } => taking.formats.push(format),
            Event::DmabufFormat { format, modifiers } => {
                let modifiers = dmabuf::modifiers(&modifiers);
                taking.shared_formats.push((format, modifiers));
            }
            Event::Done => taking.ready = true,
            Event::Stopped => taking.over = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, usize> for Shots {
    fn event(
        shots: &mut Self,
        proxy: &ExtImageCopyCaptureFrameV1,
        event: <ExtImageCopyCaptureFrameV1 as Proxy>::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let taking = &mut shots.taking[*index];
        let shared = taking.frame.as_ref().is_some_and(Pending::shared);
        match Pending::event(&mut taking.frame, proxy, event) {
            Some(Update::Presented(at)) => taking.at = Some(at),
            Some(Update::Ready(captured)) => {
                taking.captured = Some(captured);
                taking.over = true;
            }
            Some(Update::Failed) => taking.failed(shared),
            _ => {}
        }
    }
}

/// A picture of each of `outputs`, in their order, without the pointer.
pub fn take(conn: &Connection, globals: &GlobalList, outputs: &[WlOutput]) -> Vec<Option<Shot>> {
    match attempt(conn, globals, outputs) {
        Ok(shots) => shots,
        Err(error) => {
            warn!("cannot capture the screens: {error}");
            outputs.iter().map(|_| None).collect()
        }
    }
}

fn attempt(
    conn: &Connection,
    globals: &GlobalList,
    outputs: &[WlOutput],
) -> Result<Vec<Option<Shot>>, String> {
    let mut queue = conn.new_event_queue::<Shots>();
    let handle = queue.handle();
    let missing = |error: wayland_client::globals::BindError| error.to_string();
    let shm: WlShm = globals.bind(&handle, 1..=1, ()).map_err(missing)?;
    let dmabuf: Option<ZwpLinuxDmabufV1> = globals.bind(&handle, 3..=5, ()).ok();
    let sources: ExtOutputImageCaptureSourceManagerV1 =
        globals.bind(&handle, 1..=1, ()).map_err(missing)?;
    let copies: ExtImageCopyCaptureManagerV1 = globals.bind(&handle, 1..=1, ()).map_err(missing)?;
    let mut shots = Shots {
        taking: outputs.iter().map(|_| Taking::default()).collect(),
    };
    let sessions: Vec<_> = outputs
        .iter()
        .enumerate()
        .map(|(index, output)| {
            let source = sources.create_source(output, &handle, ());
            let session = copies.create_session(&source, Options::empty(), &handle, index);
            (source, session)
        })
        .collect();
    let (_waker, woken) = wake::pair().map_err(|error| error.to_string())?;
    let until = Instant::now() + PATIENCE;
    while shots.taking.iter().any(|taking| !taking.over) && Instant::now() < until {
        queue
            .dispatch_pending(&mut shots)
            .map_err(|error| error.to_string())?;
        for (index, (_, session)) in sessions.iter().enumerate() {
            let taking = &mut shots.taking[index];
            if !taking.ready || taking.frame.is_some() || taking.offer.is_some() || taking.over {
                continue;
            }
            if taking.target.is_none() {
                taking.aim(&shm, dmabuf.as_ref(), index, &handle);
            }
            if let Some(target) = taking.target.take() {
                let shared = matches!(target, Target::Shared(_));
                taking.frame = Pending::start(target, session, &handle, index);
                if taking.frame.is_none() {
                    taking.failed(shared);
                }
            }
        }
        conn.flush().map_err(|error| error.to_string())?;
        if shots.taking.iter().all(|taking| taking.over) {
            break;
        }
        let Some(read) = queue.prepare_read() else {
            continue;
        };
        wake::wait(read, woken.as_fd(), Some(until))?;
    }
    for taking in &mut shots.taking {
        taking.frame = None;
    }
    for (source, session) in sessions {
        session.destroy();
        source.destroy();
    }
    Ok(shots.taking.into_iter().map(Taking::shot).collect())
}

#[cfg(test)]
#[path = "shot_test.rs"]
mod tests;
