//! Each screen as it was right before the lock came over it. The compositor copies it on the
//! graphics card where it can: reading it into memory holds up every screen until all the card is
//! doing is done, which shows as a stutter.

use std::{
    os::fd::AsRawFd,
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
        ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1},
        ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
        ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
    },
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1::{self, ZwpLinuxBufferParamsV1},
    zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
};

use crate::{
    dmabuf::{self, Formats, SharedBuffer},
    share::{self, Image, Shared},
    shm::Buffer,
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

/// What a screen is copied into.
enum Target {
    /// Until the compositor says whether it takes it.
    Offered(Shared),
    Shared(SharedBuffer),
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
    target: Option<Target>,
    frame: Option<ExtImageCopyCaptureFrameV1>,
    at: Option<Duration>,
    taken: bool,
    over: bool,
}

impl Taking {
    /// The copy did not work out: tried again through memory, if that was not it already.
    fn failed(&mut self) {
        if let Some(frame) = self.frame.take() {
            frame.destroy();
        }
        match self.target.take() {
            Some(Target::Offered(_) | Target::Shared(_)) => self.unshared = true,
            _ => self.over = true,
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
            let made = dmabuf::usable(&self.shared_formats).find_map(|(fourcc, modifiers)| {
                Some((fourcc, share::make(size, fourcc, modifiers)?))
            });
            if let Some((fourcc, shared)) = made {
                let params = dmabuf.create_params(handle, index);
                dmabuf::add(&params, &shared);
                // Asked rather than told, as a refusal would otherwise end the connection the
                // lock is on.
                params.create(
                    size.0 as i32,
                    size.1 as i32,
                    fourcc,
                    zwp_linux_buffer_params_v1::Flags::empty(),
                );
                self.target = Some(Target::Offered(shared));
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
        let size = self.size?;
        let pixels = match self.target.filter(|_| self.taken)? {
            Target::Shared(buffer) => {
                share::wait_written(&buffer.shared.fd);
                Pixels::Shared(buffer.shared.image.clone())
            }
            Target::Mapped(buffer) => Pixels::Mapped(buffer),
            Target::Offered(_) => return None,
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
        use zwp_linux_buffer_params_v1::Event;
        let taking = &mut shots.taking[*index];
        match event {
            Event::Created { buffer } => match taking.target.take() {
                Some(Target::Offered(shared)) => {
                    taking.target = Some(Target::Shared(SharedBuffer { shared, buffer }));
                }
                other => {
                    buffer.destroy();
                    taking.target = other;
                }
            },
            Event::Failed => {
                debug!("the compositor takes no image on the graphics card");
                taking.failed();
            }
            _ => {}
        }
        params.destroy();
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
            Event::BufferSize { width, height } => taking.size = Some((width, height)),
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
        _: &ExtImageCopyCaptureFrameV1,
        event: <ExtImageCopyCaptureFrameV1 as Proxy>::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_frame_v1::Event;
        let taking = &mut shots.taking[*index];
        match event {
            Event::PresentationTime {
                tv_sec_hi,
                tv_sec_lo,
                tv_nsec,
            } => {
                let seconds = (u64::from(tv_sec_hi) << 32) | u64::from(tv_sec_lo);
                taking.at = Some(Duration::new(seconds, tv_nsec));
            }
            Event::Ready => {
                taking.taken = true;
                taking.over = true;
            }
            Event::Failed { reason } => {
                debug!(?reason, "a screen could not be captured");
                taking.failed();
            }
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
            if !taking.ready || taking.frame.is_some() || taking.over {
                continue;
            }
            if taking.target.is_none() {
                taking.aim(&shm, dmabuf.as_ref(), index, &handle);
            }
            let buffer = match &taking.target {
                Some(Target::Shared(shared)) => &shared.buffer,
                Some(Target::Mapped(mapped)) => &mapped.buffer,
                Some(Target::Offered(_)) | None => continue,
            };
            let (width, height) = taking.size.unwrap_or_default();
            let frame = session.create_frame(&handle, index);
            frame.attach_buffer(buffer);
            frame.damage_buffer(0, 0, width as i32, height as i32);
            frame.capture();
            taking.frame = Some(frame);
        }
        conn.flush().map_err(|error| error.to_string())?;
        if shots.taking.iter().all(|taking| taking.over) {
            break;
        }
        let Some(read) = queue.prepare_read() else {
            continue;
        };
        wake::wait(read, woken.as_raw_fd(), Some(until))?;
    }
    for taking in &mut shots.taking {
        if let Some(frame) = taking.frame.take() {
            frame.destroy();
        }
    }
    for (source, session) in sessions {
        session.destroy();
        source.destroy();
    }
    Ok(shots.taking.into_iter().map(Taking::shot).collect())
}
