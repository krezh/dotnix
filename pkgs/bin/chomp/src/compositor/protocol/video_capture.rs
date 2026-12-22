use std::time::Instant;

use anyhow::{Context, Result};
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum, delegate_noop,
    globals::GlobalListContents,
    protocol::{wl_buffer, wl_output, wl_registry},
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1::{self, ZwpLinuxBufferParamsV1},
    zwp_linux_dmabuf_v1::{self, ZwpLinuxDmabufV1},
};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
    zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
};

use super::toplevel_frame::{COPY_TIMEOUT, dispatch_until, dmabuf_buffer};
use crate::render::Rect;
use crate::replay::hardware::HardwareFrame;

struct CaptureState {
    active_frame: Option<ZwlrScreencopyFrameV1>,
    width: Option<u32>,
    height: Option<u32>,
    format: Option<u32>,
    offered: bool,
    ready: bool,
    failed: bool,
    y_inverted: bool,
    timestamp_micros: Option<i64>,
}

impl CaptureState {
    fn new(active_frame: Option<ZwlrScreencopyFrameV1>) -> Self {
        Self {
            active_frame,
            width: None,
            height: None,
            format: None,
            offered: false,
            ready: false,
            failed: false,
            y_inverted: false,
            timestamp_micros: None,
        }
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, ()> for CaptureState {
    fn event(
        state: &mut Self,
        proxy: &ZwlrScreencopyFrameV1,
        event: zwlr_screencopy_frame_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if !state
            .active_frame
            .as_ref()
            .is_some_and(|current| current == proxy)
        {
            return;
        }
        match event {
            zwlr_screencopy_frame_v1::Event::LinuxDmabuf {
                format,
                width,
                height,
            } => {
                state.format = Some(format);
                state.width = Some(width);
                state.height = Some(height);
            }
            zwlr_screencopy_frame_v1::Event::BufferDone => state.offered = true,
            zwlr_screencopy_frame_v1::Event::Flags {
                flags: WEnum::Value(flags),
            } => {
                state.y_inverted = flags.contains(zwlr_screencopy_frame_v1::Flags::YInvert);
            }
            zwlr_screencopy_frame_v1::Event::Ready {
                tv_sec_hi,
                tv_sec_lo,
                tv_nsec,
            } => {
                let seconds = (i64::from(tv_sec_hi) << 32) | i64::from(tv_sec_lo);
                state.timestamp_micros = Some(seconds * 1_000_000 + i64::from(tv_nsec) / 1_000);
                state.ready = true;
            }
            zwlr_screencopy_frame_v1::Event::Failed => state.failed = true,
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

impl Dispatch<ZwpLinuxDmabufV1, ()> for CaptureState {
    fn event(
        _state: &mut Self,
        _proxy: &ZwpLinuxDmabufV1,
        _event: zwp_linux_dmabuf_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwpLinuxBufferParamsV1, ()> for CaptureState {
    fn event(
        _state: &mut Self,
        _proxy: &ZwpLinuxBufferParamsV1,
        _event: zwp_linux_buffer_params_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(CaptureState: ignore wl_buffer::WlBuffer);
delegate_noop!(CaptureState: ignore ZwlrScreencopyManagerV1);

pub struct VideoCapture {
    event_queue: wayland_client::EventQueue<CaptureState>,
    manager: ZwlrScreencopyManagerV1,
    dmabuf: ZwpLinuxDmabufV1,
    overlay_cursor: i32,
}

impl VideoCapture {
    /// `overlay_cursor` draws the mouse cursor into captured frames.
    pub fn new(connection: &Connection, overlay_cursor: bool) -> Result<Self> {
        use wayland_client::globals::registry_queue_init;

        let (globals, mut event_queue) =
            registry_queue_init::<CaptureState>(connection).context("Failed to init registry")?;
        let qh = event_queue.handle();
        let manager = globals
            .bind(&qh, 3..=3, ())
            .context("zwlr_screencopy_manager_v1 version 3 is unavailable")?;
        let dmabuf = globals
            .bind(&qh, 3..=5, ())
            .context("zwp_linux_dmabuf_v1 is unavailable")?;
        let mut state = CaptureState::new(None);
        event_queue.roundtrip(&mut state)?;
        event_queue.roundtrip(&mut state)?;
        Ok(Self {
            event_queue,
            manager,
            dmabuf,
            overlay_cursor: overlay_cursor.into(),
        })
    }

    pub fn probe_region(
        &mut self,
        output: &wl_output::WlOutput,
        rect: Rect,
    ) -> Result<(u32, u32, u32)> {
        let (frame, state) = self.request_region(output, rect, Instant::now() + COPY_TIMEOUT)?;
        let result = (|| {
            Ok((
                state.width.context("No capture width received")?,
                state.height.context("No capture height received")?,
                state
                    .format
                    .context("The compositor did not offer DMA-BUF screencopy")?,
            ))
        })();
        frame.destroy();
        let _ = self.event_queue.flush();
        result
    }

    pub fn capture_region(
        &mut self,
        output: &wl_output::WlOutput,
        rect: Rect,
        hardware: &HardwareFrame,
    ) -> Result<(i64, bool)> {
        let deadline = Instant::now() + COPY_TIMEOUT;
        let (frame, mut state) = self.request_region(output, rect, deadline)?;
        let result = (|| {
            let width = state.width.context("No capture width received")?;
            let height = state.height.context("No capture height received")?;
            anyhow::ensure!(
                hardware.dimensions() == (width, height),
                "Capture dimensions changed to {width}x{height}"
            );
            let format = state
                .format
                .context("The compositor did not offer DMA-BUF screencopy")?;
            anyhow::ensure!(
                hardware.matches_drm_fourcc(format),
                "Capture format changed to {format:#x}"
            );
            let qh = self.event_queue.handle();
            let (params, buffer) = dmabuf_buffer(&self.dmabuf, &qh, hardware, format)?;
            let copy_result = (|| {
                frame.copy(&buffer);
                dispatch_until(
                    &mut self.event_queue,
                    &mut state,
                    deadline.saturating_duration_since(Instant::now()),
                    |state| state.ready || state.failed,
                )
                .context("Waiting for the compositor to copy the frame")?;
                anyhow::ensure!(!state.failed, "The compositor rejected DMA-BUF screencopy");
                Ok((
                    state
                        .timestamp_micros
                        .context("The compositor omitted the capture timestamp")?,
                    state.y_inverted,
                ))
            })();
            buffer.destroy();
            params.destroy();
            copy_result
        })();
        frame.destroy();
        let _ = self.event_queue.flush();
        result
    }

    fn request_region(
        &mut self,
        output: &wl_output::WlOutput,
        rect: Rect,
        deadline: Instant,
    ) -> Result<(ZwlrScreencopyFrameV1, CaptureState)> {
        let qh = self.event_queue.handle();
        let frame = self.manager.capture_output_region(
            self.overlay_cursor,
            output,
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            &qh,
            (),
        );
        let mut state = CaptureState::new(Some(frame.clone()));
        let wait_result = (|| {
            dispatch_until(
                &mut self.event_queue,
                &mut state,
                deadline.saturating_duration_since(Instant::now()),
                |state| state.offered || state.failed,
            )
            .context("Waiting for the screencopy buffer offer")?;
            anyhow::ensure!(!state.failed, "The compositor rejected the capture request");
            Ok(())
        })();
        if let Err(error) = wait_result {
            frame.destroy();
            let _ = self.event_queue.flush();
            return Err(error);
        }
        Ok((frame, state))
    }
}
