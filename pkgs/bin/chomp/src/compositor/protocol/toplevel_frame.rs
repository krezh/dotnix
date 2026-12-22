//! DMA-BUF submission and bounded event dispatch for Wayland capture.

use std::fmt;
use std::io::ErrorKind;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use nix::errno::Errno;
use nix::poll::{PollFd, PollFlags, ppoll};
use wayland_client::{
    Dispatch, EventQueue, Proxy, QueueHandle, backend::WaylandError, protocol::wl_buffer,
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1::{self, ZwpLinuxBufferParamsV1},
    zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
};

use crate::replay::hardware::HardwareFrame;

pub(super) const COPY_TIMEOUT: Duration = Duration::from_secs(1);

/// The compositor did not answer in time. It may still answer a later capture.
#[derive(Debug)]
pub struct CaptureTimeout;

impl fmt::Display for CaptureTimeout {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Timed out waiting for Wayland capture")
    }
}

impl std::error::Error for CaptureTimeout {}

/// A wl_buffer over the encoder's frame. Destroy both once the copy is over.
pub(super) fn dmabuf_buffer<S>(
    dmabuf: &ZwpLinuxDmabufV1,
    qh: &QueueHandle<S>,
    hardware: &HardwareFrame,
    format: u32,
) -> Result<(ZwpLinuxBufferParamsV1, wl_buffer::WlBuffer)>
where
    S: Dispatch<ZwpLinuxBufferParamsV1, ()> + Dispatch<wl_buffer::WlBuffer, ()> + 'static,
{
    anyhow::ensure!(
        hardware.matches_drm_fourcc(format),
        "DMA-BUF format {format:#x} does not match the encoder capture format"
    );
    let mapping = hardware.dmabuf();
    // Since linux-dmabuf v5, mixed modifiers are a fatal protocol error.
    anyhow::ensure!(
        dmabuf.version() < 5 || mapping.uniform_modifier(),
        "DMA-BUF planes have different modifiers"
    );
    let (width, height) = mapping.dimensions();
    let params = dmabuf.create_params(qh, ());
    for (index, (fd, plane)) in mapping.planes().enumerate() {
        params.add(
            fd,
            index as u32,
            plane.offset,
            plane.pitch,
            (plane.modifier >> 32) as u32,
            plane.modifier as u32,
        );
    }
    let buffer = params.create_immed(
        width,
        height,
        format,
        zwp_linux_buffer_params_v1::Flags::empty(),
        qh,
        (),
    );
    Ok((params, buffer))
}

/// Dispatches until `finished` holds. A compositor may answer a copy only
/// once the window draws again, so a window that stops drawing or closes
/// mid-copy would otherwise hang the caller forever.
pub(super) fn dispatch_until<S>(
    queue: &mut EventQueue<S>,
    state: &mut S,
    timeout: Duration,
    finished: impl Fn(&S) -> bool,
) -> Result<()> {
    let deadline = Instant::now() + timeout;
    loop {
        queue.dispatch_pending(state)?;
        if finished(state) {
            return Ok(());
        }
        queue.flush()?;
        let Some(guard) = queue.prepare_read() else {
            continue;
        };
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(CaptureTimeout.into());
        }
        let mut waiting = [PollFd::new(guard.connection_fd(), PollFlags::POLLIN)];
        match ppoll(&mut waiting, Some(remaining.into()), None) {
            Ok(0) | Err(Errno::EINTR) => continue,
            Err(error) => return Err(error).context("Failed to poll the Wayland connection"),
            Ok(_) => match guard.read() {
                Ok(_) => {}
                Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
                Err(error) => return Err(error).context("Failed to read Wayland events"),
            },
        }
    }
}

#[cfg(test)]
#[path = "toplevel_frame_test.rs"]
mod tests;
