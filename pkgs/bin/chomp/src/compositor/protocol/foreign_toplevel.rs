//! Window capture through ext-image-copy-capture, for compositors such as
//! umbriel that offer it with ext-foreign-toplevel sources.
//!
//! A window is named by its ext-foreign-toplevel identifier, the same string
//! the compositor's own IPC reports for it.

use anyhow::{Context, Result};
use nix::sys::time::TimeValLike;
use nix::time::{ClockId, clock_gettime};
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, WEnum, delegate_noop, event_created_child,
    globals::GlobalListContents,
    protocol::{wl_buffer, wl_output, wl_registry},
};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
    ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
};
use wayland_protocols::ext::image_capture_source::v1::client::{
    ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
    ext_image_capture_source_v1::ExtImageCaptureSourceV1,
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1, FailureReason},
    ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
    ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1::ZwpLinuxBufferParamsV1, zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
};

use super::toplevel_frame::{COPY_TIMEOUT, dispatch_until, dmabuf_buffer};
use crate::replay::hardware::HardwareFrame;

/// Formats the encoder can take, best first.
const FORMATS: [u32; 2] = [u32::from_le_bytes(*b"XR24"), u32::from_le_bytes(*b"AR24")];

/// What a session last told us about the buffers it accepts. A session sends
/// its constraints again, ended by `done`, whenever they change.
#[derive(Default)]
struct Constraints {
    width: Option<u32>,
    height: Option<u32>,
    formats: Vec<(u32, Vec<u64>)>,
    done: bool,
}

impl Constraints {
    /// Constraints arriving after `done` start a new set.
    fn update(&mut self) -> &mut Self {
        if self.done {
            *self = Self::default();
        }
        self
    }

    /// The best format the encoder can take, with the modifiers allowed for it.
    fn format(&self) -> Option<&(u32, Vec<u64>)> {
        FORMATS
            .iter()
            .find_map(|wanted| self.formats.iter().find(|(format, _)| format == wanted))
    }
}

#[derive(Default)]
struct FrameState {
    active: Option<ExtImageCopyCaptureFrameV1>,
    ready: bool,
    failed: Option<WEnum<FailureReason>>,
    y_inverted: bool,
    timestamp_micros: Option<i64>,
}

#[derive(Default)]
struct CaptureState {
    toplevels: Vec<(ExtForeignToplevelHandleV1, Option<String>)>,
    constraints: Constraints,
    stopped: bool,
    frame: FrameState,
}

impl CaptureState {
    fn toplevel(&self, identifier: &str) -> Option<&ExtForeignToplevelHandleV1> {
        self.toplevels
            .iter()
            .find(|(_, id)| id.as_deref() == Some(identifier))
            .map(|(handle, _)| handle)
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for CaptureState {
    fn event(
        state: &mut Self,
        _proxy: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event {
            state.toplevels.push((toplevel, None));
        }
    }

    event_created_child!(CaptureState, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for CaptureState {
    fn event(
        state: &mut Self,
        proxy: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            ext_foreign_toplevel_handle_v1::Event::Identifier { identifier } => {
                if let Some((_, id)) = state
                    .toplevels
                    .iter_mut()
                    .find(|(handle, _)| handle == proxy)
                {
                    *id = Some(identifier);
                }
            }
            ext_foreign_toplevel_handle_v1::Event::Closed => {
                state.toplevels.retain(|(handle, _)| handle != proxy);
                proxy.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for CaptureState {
    fn event(
        state: &mut Self,
        _proxy: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            ext_image_copy_capture_session_v1::Event::BufferSize { width, height } => {
                let constraints = state.constraints.update();
                constraints.width = Some(width);
                constraints.height = Some(height);
            }
            ext_image_copy_capture_session_v1::Event::DmabufFormat { format, modifiers } => {
                let modifiers = modifiers
                    .chunks_exact(8)
                    .map(|bytes| u64::from_ne_bytes(bytes.try_into().unwrap()))
                    .collect();
                state.constraints.update().formats.push((format, modifiers));
            }
            ext_image_copy_capture_session_v1::Event::Done => state.constraints.done = true,
            ext_image_copy_capture_session_v1::Event::Stopped => state.stopped = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for CaptureState {
    fn event(
        state: &mut Self,
        proxy: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if !state
            .frame
            .active
            .as_ref()
            .is_some_and(|current| current == proxy)
        {
            return;
        }
        match event {
            ext_image_copy_capture_frame_v1::Event::Transform { transform } => {
                state.frame.y_inverted =
                    matches!(transform, WEnum::Value(wl_output::Transform::Flipped180));
            }
            ext_image_copy_capture_frame_v1::Event::PresentationTime {
                tv_sec_hi,
                tv_sec_lo,
                tv_nsec,
            } => {
                let seconds = (i64::from(tv_sec_hi) << 32) | i64::from(tv_sec_lo);
                state.frame.timestamp_micros =
                    Some(seconds * 1_000_000 + i64::from(tv_nsec) / 1_000);
            }
            ext_image_copy_capture_frame_v1::Event::Ready => state.frame.ready = true,
            ext_image_copy_capture_frame_v1::Event::Failed { reason } => {
                state.frame.failed = Some(reason);
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for CaptureState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(CaptureState: ignore ZwpLinuxDmabufV1);
delegate_noop!(CaptureState: ignore ZwpLinuxBufferParamsV1);
delegate_noop!(CaptureState: ignore wl_buffer::WlBuffer);
delegate_noop!(CaptureState: ExtImageCaptureSourceV1);
delegate_noop!(CaptureState: ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(CaptureState: ExtImageCopyCaptureManagerV1);

/// One window being captured. Its buffer constraints live in the state.
struct Session {
    identifier: String,
    source: ExtImageCaptureSourceV1,
    session: ExtImageCopyCaptureSessionV1,
}

impl Session {
    fn destroy(self) {
        self.session.destroy();
        self.source.destroy();
    }
}

pub struct ForeignToplevelCapture {
    event_queue: EventQueue<CaptureState>,
    state: CaptureState,
    sources: ExtForeignToplevelImageCaptureSourceManagerV1,
    manager: ExtImageCopyCaptureManagerV1,
    dmabuf: ZwpLinuxDmabufV1,
    session: Option<Session>,
}

impl ForeignToplevelCapture {
    pub fn new(connection: &Connection) -> Result<Self> {
        use wayland_client::globals::registry_queue_init;

        let (globals, mut event_queue) =
            registry_queue_init::<CaptureState>(connection).context("Failed to init registry")?;
        let qh = event_queue.handle();
        let _list: ExtForeignToplevelListV1 = globals
            .bind(&qh, 1..=1, ())
            .context("ext_foreign_toplevel_list_v1 not available")?;
        let sources = globals
            .bind(&qh, 1..=1, ())
            .context("ext_foreign_toplevel_image_capture_source_manager_v1 not available")?;
        let manager = globals
            .bind(&qh, 1..=1, ())
            .context("ext_image_copy_capture_manager_v1 not available")?;
        let dmabuf = globals
            .bind(&qh, 3..=5, ())
            .context("zwp_linux_dmabuf_v1 not available")?;
        let mut state = CaptureState::default();
        event_queue.roundtrip(&mut state)?;
        event_queue.roundtrip(&mut state)?;

        Ok(Self {
            event_queue,
            state,
            sources,
            manager,
            dmabuf,
            session: None,
        })
    }

    /// Opens a session on the window and returns its size and the format
    /// the encoder should allocate.
    pub fn probe_hardware(&mut self, identifier: &str) -> Result<(u32, u32, u32)> {
        self.open(identifier)?;
        let constraints = &self.state.constraints;
        let width = constraints.width.context("No toplevel width received")?;
        let height = constraints.height.context("No toplevel height received")?;
        let (format, _) = constraints
            .format()
            .context("The compositor offered no DMA-BUF format the encoder takes")?;
        Ok((width, height, *format))
    }

    pub fn capture_hardware(
        &mut self,
        identifier: &str,
        hardware: &HardwareFrame,
    ) -> Result<(i64, bool)> {
        if self
            .session
            .as_ref()
            .is_none_or(|session| session.identifier != identifier)
        {
            self.open(identifier)?;
        }
        self.event_queue.dispatch_pending(&mut self.state)?;
        if !self.state.constraints.done {
            dispatch_until(
                &mut self.event_queue,
                &mut self.state,
                COPY_TIMEOUT,
                |state| state.constraints.done || state.stopped,
            )?;
        }
        anyhow::ensure!(!self.state.stopped, "The window is no longer capturable");
        let constraints = &self.state.constraints;
        let size = (
            constraints.width.context("No toplevel width received")?,
            constraints.height.context("No toplevel height received")?,
        );
        anyhow::ensure!(
            hardware.dimensions() == size,
            "Toplevel dimensions changed to {}x{}",
            size.0,
            size.1
        );
        let (format, modifiers) = constraints
            .formats
            .iter()
            .find(|(format, _)| hardware.matches_drm_fourcc(*format))
            .context("The compositor no longer offers the encoder's DMA-BUF format")?;
        for (_, plane) in hardware.dmabuf().planes() {
            anyhow::ensure!(
                modifiers.contains(&plane.modifier),
                "The compositor does not take DMA-BUF modifier {:#x}",
                plane.modifier
            );
        }

        let (width, height) = size;
        let damage_width = i32::try_from(width).context("Toplevel width exceeds i32")?;
        let damage_height = i32::try_from(height).context("Toplevel height exceeds i32")?;
        let session = &self.session.as_ref().context("No capture session")?.session;
        let qh = self.event_queue.handle();
        let (params, buffer) = dmabuf_buffer(&self.dmabuf, &qh, hardware, *format)?;
        let frame = session.create_frame(&qh, ());
        self.state.frame = FrameState {
            active: Some(frame.clone()),
            ..FrameState::default()
        };
        frame.attach_buffer(&buffer);
        frame.damage_buffer(0, 0, damage_width, damage_height);
        frame.capture();
        let result = (|| {
            dispatch_until(
                &mut self.event_queue,
                &mut self.state,
                COPY_TIMEOUT,
                |state| state.frame.ready || state.frame.failed.is_some(),
            )?;
            match self.state.frame.failed {
                None => {}
                Some(WEnum::Value(FailureReason::BufferConstraints)) => {
                    let constraints = &self.state.constraints;
                    anyhow::bail!(
                        "Toplevel dimensions changed to {}x{}",
                        constraints.width.unwrap_or(0),
                        constraints.height.unwrap_or(0)
                    );
                }
                Some(WEnum::Value(FailureReason::Stopped)) => {
                    anyhow::bail!("The window is no longer capturable")
                }
                Some(reason) => anyhow::bail!("The compositor rejected the capture: {reason:?}"),
            }
            let timestamp = match self.state.frame.timestamp_micros {
                Some(timestamp) => timestamp,
                None => monotonic_micros()?,
            };
            Ok((timestamp, self.state.frame.y_inverted))
        })();
        self.state.frame.active = None;
        frame.destroy();
        buffer.destroy();
        params.destroy();
        let _ = self.event_queue.flush();
        if result.is_err() {
            self.close();
        }
        result
    }

    /// Replaces any open session with one on `identifier` and waits for its
    /// first constraints.
    fn open(&mut self, identifier: &str) -> Result<()> {
        self.close();
        if self.state.toplevel(identifier).is_none() {
            self.event_queue.roundtrip(&mut self.state)?;
        }
        let handle = self
            .state
            .toplevel(identifier)
            .with_context(|| format!("No window has the identifier {identifier}"))?
            .clone();
        let qh = self.event_queue.handle();
        let source = self.sources.create_source(&handle, &qh, ());
        let session = self
            .manager
            .create_session(&source, Options::empty(), &qh, ());
        self.session = Some(Session {
            identifier: identifier.to_string(),
            source,
            session,
        });
        dispatch_until(
            &mut self.event_queue,
            &mut self.state,
            COPY_TIMEOUT,
            |state| state.constraints.done || state.stopped,
        )?;
        anyhow::ensure!(!self.state.stopped, "The window is no longer capturable");
        Ok(())
    }

    fn close(&mut self) {
        if let Some(session) = self.session.take() {
            session.destroy();
        }
        self.state.constraints = Constraints::default();
        self.state.stopped = false;
    }
}

impl Drop for ForeignToplevelCapture {
    fn drop(&mut self) {
        self.close();
        let _ = self.event_queue.flush();
    }
}

fn monotonic_micros() -> Result<i64> {
    let now =
        clock_gettime(ClockId::CLOCK_MONOTONIC).context("Failed to read the monotonic clock")?;
    Ok(now.num_microseconds())
}

#[cfg(test)]
#[path = "foreign_toplevel_test.rs"]
mod tests;
