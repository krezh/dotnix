//! Pieces shared by the toplevel capture protocols: wrapping an encoder frame
//! as a DMA-BUF and waiting for a copy that may never arrive.

use std::io::ErrorKind;
use std::os::fd::{AsRawFd, BorrowedFd};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use wayland_client::{
    Dispatch, EventQueue, QueueHandle, backend::WaylandError, protocol::wl_buffer,
};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1::{self, ZwpLinuxBufferParamsV1},
    zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
};

use crate::replay::hardware::HardwareFrame;

pub(super) const COPY_TIMEOUT: Duration = Duration::from_secs(1);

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
    let descriptor = hardware.descriptor();
    anyhow::ensure!(
        descriptor.nb_layers == 1,
        "Multi-layer DMA-BUF is unsupported"
    );
    let (width, height) = hardware.dimensions();
    let params = dmabuf.create_params(qh, ());
    let layer = &descriptor.layers[0];
    for plane_index in 0..layer.nb_planes {
        let plane = &layer.planes[plane_index as usize];
        let object = &descriptor.objects[plane.object_index as usize];
        let fd = unsafe { BorrowedFd::borrow_raw(object.fd) };
        params.add(
            fd,
            plane_index as u32,
            plane.offset as u32,
            plane.pitch as u32,
            (object.format_modifier >> 32) as u32,
            object.format_modifier as u32,
        );
    }
    let buffer = params.create_immed(
        width as i32,
        height as i32,
        format,
        zwp_linux_buffer_params_v1::Flags::empty(),
        qh,
        (),
    );
    Ok((params, buffer))
}

/// The modifier the encoder allocated its frame with.
pub(super) fn dmabuf_modifier(hardware: &HardwareFrame) -> u64 {
    let descriptor = hardware.descriptor();
    descriptor.objects[0].format_modifier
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
        anyhow::ensure!(!remaining.is_zero(), "Timed out waiting for toplevel frame");
        let mut poll_fd = libc::pollfd {
            fd: guard.connection_fd().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let timeout_ms = remaining.as_millis().clamp(1, i32::MAX as u128) as i32;
        match unsafe { libc::poll(&mut poll_fd, 1, timeout_ms) } {
            0 => {}
            ready if ready > 0 => match guard.read() {
                Ok(_) => {}
                Err(WaylandError::Io(error)) if error.kind() == ErrorKind::WouldBlock => {}
                Err(error) => return Err(error).context("Failed to read Wayland events"),
            },
            _ => {
                let error = std::io::Error::last_os_error();
                if error.kind() != ErrorKind::Interrupted {
                    return Err(error).context("Failed to poll the Wayland connection");
                }
            }
        }
    }
}
