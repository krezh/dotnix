//! Wayland screencopy protocol handling

use anyhow::{Context, Result};
use std::time::Instant;
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, delegate_noop,
    globals::GlobalListContents,
    protocol::{wl_buffer, wl_callback, wl_display, wl_output, wl_registry, wl_shm, wl_shm_pool},
};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
    zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1,
};

use super::shm::CaptureShm;
use super::toplevel_frame::{COPY_TIMEOUT, dispatch_until};
use crate::capture::buffer::{CapturedImage, PixelFormat};
use crate::render::Rect;

#[derive(Default)]
pub(super) struct CaptureState {
    active_frame: Option<ZwlrScreencopyFrameV1>,
    pending_sync: Option<wl_callback::WlCallback>,
    width: Option<u32>,
    height: Option<u32>,
    stride: Option<u32>,
    format: Option<wl_shm::Format>,
    buffer_done: bool,
    ready: bool,
    failed: bool,
    y_inverted: bool,
}

fn matches_active<T: PartialEq>(active: Option<&T>, proxy: &T) -> bool {
    active.is_some_and(|current| current == proxy)
}

impl CaptureState {
    fn offer_finished(&self, version: u32) -> bool {
        // Only v3 and later delimit a list of supported buffer types with buffer_done.
        self.failed || self.buffer_done || (version < 3 && self.width.is_some())
    }

    fn is_complete(&self) -> bool {
        self.ready || self.failed
    }

    fn to_result(&self) -> Result<()> {
        if self.failed {
            anyhow::bail!("Screen capture failed - compositor rejected the capture request");
        }
        anyhow::ensure!(self.ready, "The compositor did not complete the capture");
        Ok(())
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
        use wayland_client::WEnum;
        if !matches_active(state.active_frame.as_ref(), proxy) {
            return;
        }
        match event {
            zwlr_screencopy_frame_v1::Event::Buffer {
                format,
                width,
                height,
                stride,
            } => {
                log::debug!(
                    "Buffer: {}x{}, stride: {}, format: {:?}",
                    width,
                    height,
                    stride,
                    format
                );
                state.width = Some(width);
                state.height = Some(height);
                state.stride = Some(stride);
                if let WEnum::Value(fmt) = format {
                    state.format = Some(fmt);
                }
            }
            zwlr_screencopy_frame_v1::Event::BufferDone => state.buffer_done = true,
            zwlr_screencopy_frame_v1::Event::Flags {
                flags: WEnum::Value(flags),
            } => {
                state.y_inverted = flags.contains(zwlr_screencopy_frame_v1::Flags::YInvert);
            }
            zwlr_screencopy_frame_v1::Event::Ready { .. } => {
                log::info!("Frame ready");
                state.ready = true;
            }
            zwlr_screencopy_frame_v1::Event::Failed => {
                log::error!("Capture failed");
                state.failed = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for CaptureState {
    fn event(
        state: &mut Self,
        callback: &wl_callback::WlCallback,
        _event: wl_callback::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if matches_active(state.pending_sync.as_ref(), callback) {
            state.pending_sync = None;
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

// Delegate no-op for basic Wayland types
delegate_noop!(CaptureState: ignore wl_registry::WlRegistry);
delegate_noop!(CaptureState: ignore wl_shm::WlShm);
delegate_noop!(CaptureState: ignore wl_shm_pool::WlShmPool);
delegate_noop!(CaptureState: ignore wl_buffer::WlBuffer);
delegate_noop!(CaptureState: ignore ZwlrScreencopyManagerV1);

/// A bound screencopy interface, reusable for any number of captures.
///
/// Binding the globals is a full registry enumeration and a roundtrip, so it is
/// done once per connection rather than once per captured output.
pub struct Screencopy {
    event_queue: wayland_client::EventQueue<CaptureState>,
    display: wl_display::WlDisplay,
    manager: ZwlrScreencopyManagerV1,
    shm: wl_shm::WlShm,
    overlay_cursor: i32,
}

impl Screencopy {
    /// Binds the screencopy and shm globals on `conn`. `overlay_cursor` draws
    /// the mouse cursor into captured frames.
    pub fn new(conn: &Connection, overlay_cursor: bool) -> Result<Self> {
        use wayland_client::globals::registry_queue_init;

        let (globals, event_queue) =
            registry_queue_init::<CaptureState>(conn).context("Failed to init registry")?;
        let qh = event_queue.handle();

        let manager = globals
            .bind(&qh, 1..=3, ())
            .context("zwlr_screencopy_manager_v1 not available")?;

        let shm = globals
            .bind(&qh, 1..=1, ())
            .context("wl_shm not available")?;

        Ok(Self {
            event_queue,
            display: conn.display(),
            manager,
            shm,
            overlay_cursor: overlay_cursor.into(),
        })
    }

    pub fn capture(
        &mut self,
        output: &wl_output::WlOutput,
        transform: wl_output::Transform,
    ) -> Result<CapturedImage> {
        let qh = self.event_queue.handle();
        let frame = self
            .manager
            .capture_output(self.overlay_cursor, output, &qh, ());
        capture_frame(self, frame, transform)
    }

    pub fn capture_region(
        &mut self,
        output: &wl_output::WlOutput,
        rect: Rect,
        transform: wl_output::Transform,
    ) -> Result<CapturedImage> {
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
        capture_frame(self, frame, transform)
    }
}

struct FrameGuard(ZwlrScreencopyFrameV1);

impl Drop for FrameGuard {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

struct ShmBufferGuard {
    buffer: wl_buffer::WlBuffer,
    pool: wl_shm_pool::WlShmPool,
}

impl Drop for ShmBufferGuard {
    fn drop(&mut self) {
        self.buffer.destroy();
        self.pool.destroy();
    }
}

struct ShmLayout {
    width: i32,
    height: i32,
    stride: i32,
    pool_size: i32,
}

fn checked_shm_layout(width: u32, height: u32, stride: u32) -> Result<ShmLayout> {
    anyhow::ensure!(
        width > 0 && height > 0,
        "Screencopy dimensions must be positive ({width}x{height})"
    );
    let min_stride = width
        .checked_mul(4)
        .context("Screencopy width byte size overflow")?;
    anyhow::ensure!(
        stride >= min_stride,
        "Screencopy stride {stride} is shorter than minimum {min_stride}"
    );
    let width = i32::try_from(width).context("Screencopy width exceeds i32")?;
    let height = i32::try_from(height).context("Screencopy height exceeds i32")?;
    let stride = i32::try_from(stride).context("Screencopy stride exceeds i32")?;
    let pool_size = stride
        .checked_mul(height)
        .context("Screencopy buffer size exceeds i32")?;
    Ok(ShmLayout {
        width,
        height,
        stride,
        pool_size,
    })
}

fn capture_frame(
    screencopy: &mut Screencopy,
    frame: ZwlrScreencopyFrameV1,
    transform: wl_output::Transform,
) -> Result<CapturedImage> {
    let event_queue = &mut screencopy.event_queue;
    let qh = event_queue.handle();
    let frame = FrameGuard(frame);
    let mut capture_state = CaptureState {
        active_frame: Some(frame.0.clone()),
        ..CaptureState::default()
    };
    let deadline = Instant::now() + COPY_TIMEOUT;
    let remaining = || deadline.saturating_duration_since(Instant::now());
    let result = (|| {
        let version = frame.0.version();
        dispatch_until(event_queue, &mut capture_state, remaining(), |state| {
            state.offer_finished(version)
        })
        .context("Waiting for the screencopy buffer offer")?;
        anyhow::ensure!(
            !capture_state.failed,
            "The compositor rejected the capture request"
        );

        let width = capture_state.width.context("No buffer width received")?;
        let height = capture_state.height.context("No buffer height received")?;
        let stride = capture_state.stride.context("No stride received")?;
        let shm_format = capture_state
            .format
            .context("No supported pixel format received")?;
        let format = match shm_format {
            wl_shm::Format::Argb8888 => PixelFormat::Argb8888,
            wl_shm::Format::Xrgb8888 => PixelFormat::Xrgb8888,
            wl_shm::Format::Abgr8888 => PixelFormat::Abgr8888,
            wl_shm::Format::Xbgr8888 => PixelFormat::Xbgr8888,
            other => anyhow::bail!("Unsupported screencopy pixel format: {:?}", other),
        };

        let layout = checked_shm_layout(width, height, stride)?;
        let storage = CaptureShm::new(layout.pool_size)?;
        let pool = storage.create_pool(&screencopy.shm, &qh);
        let buffer = pool.create_buffer(
            0,
            layout.width,
            layout.height,
            layout.stride,
            shm_format,
            &qh,
            (),
        );
        let shm_guard = ShmBufferGuard { buffer, pool };
        frame.0.copy(&shm_guard.buffer);
        dispatch_until(
            event_queue,
            &mut capture_state,
            remaining(),
            CaptureState::is_complete,
        )
        .context("Waiting for the compositor to copy the frame")?;
        capture_state.to_result()?;
        drop(shm_guard);
        drop(frame);

        // Only synchronize destruction if the compositor still has a writable mapping after Ready.
        let data = storage.into_pixels(deadline, || {
            capture_state.pending_sync = Some(screencopy.display.sync(&qh, ()));
            dispatch_until(event_queue, &mut capture_state, remaining(), |state| {
                state.pending_sync.is_none()
            })
            .context("Waiting for the compositor to release the capture pool")
        })?;

        CapturedImage::new(data, width, height, stride, format)?
            .normalize(transform, capture_state.y_inverted)
    })();
    let _ = event_queue.flush();
    result
}

#[cfg(test)]
#[path = "screencopy_test.rs"]
mod tests;
