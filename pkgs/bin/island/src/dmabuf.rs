//! Images on the GPU the compositor copies into, such as a window or a screen, so neither side
//! waits for pixels to pass through memory.

use std::os::fd::AsFd;

use wayland_client::{Dispatch, QueueHandle, protocol::wl_buffer::WlBuffer};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1::{Flags, ZwpLinuxBufferParamsV1},
    zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
};

use crate::share::{self, ARGB8888, Shared, XRGB8888};

/// The DRM formats a capture can go into, each with the layouts it takes.
pub type Formats = Vec<(u32, Vec<u64>)>;

/// The layouts as the compositor sends them.
pub fn modifiers(bytes: &[u8]) -> Vec<u64> {
    bytes
        .chunks_exact(8)
        .filter_map(|bytes| bytes.try_into().ok().map(u64::from_ne_bytes))
        .collect()
}

/// Those of `offered` an image can be made in, the likeliest to be opaque first.
pub fn usable(offered: &Formats) -> impl Iterator<Item = (u32, &[u64])> {
    [XRGB8888, ARGB8888].into_iter().filter_map(|fourcc| {
        let (_, modifiers) = offered.iter().find(|(offered, _)| *offered == fourcc)?;
        Some((fourcc, modifiers.as_slice()))
    })
}

/// Tells the compositor of `shared`, which is one plane.
pub fn add(params: &ZwpLinuxBufferParamsV1, shared: &Shared) {
    params.add(
        shared.fd.as_fd(),
        0,
        shared.offset,
        shared.stride,
        (shared.modifier >> 32) as u32,
        shared.modifier as u32,
    );
}

/// An image on the GPU the compositor captures into, which the frontend draws as it is.
pub struct SharedBuffer {
    pub shared: Shared,
    pub buffer: WlBuffer,
}

impl SharedBuffer {
    pub fn new<D>(
        dmabuf: &ZwpLinuxDmabufV1,
        size: (u32, u32),
        fourcc: u32,
        modifiers: &[u64],
        handle: &QueueHandle<D>,
    ) -> Option<Self>
    where
        D: Dispatch<ZwpLinuxBufferParamsV1, ()> + Dispatch<WlBuffer, ()> + 'static,
    {
        let shared = share::make(size, fourcc, modifiers)?;
        let params = dmabuf.create_params(handle, ());
        add(&params, &shared);
        let buffer = params.create_immed(
            size.0 as i32,
            size.1 as i32,
            fourcc,
            Flags::empty(),
            handle,
            (),
        );
        params.destroy();
        Some(Self { shared, buffer })
    }
}

impl Drop for SharedBuffer {
    fn drop(&mut self) {
        self.buffer.destroy();
    }
}
