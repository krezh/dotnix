//! Images on the GPU the compositor copies into, such as a window or a screen, so neither side
//! waits for pixels to pass through memory.

#![forbid(unsafe_code)]

use wayland_client::{Dispatch, QueueHandle, protocol::wl_buffer::WlBuffer};
use wayland_protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1::{Event, Flags, ZwpLinuxBufferParamsV1},
    zwp_linux_dmabuf_v1::ZwpLinuxDmabufV1,
};

use super::{ARGB8888, Lease, Shared, XRGB8888};
use crate::wake::Waker;

/// The DRM formats a capture can go into, each with the layouts it takes.
pub type Formats = Vec<(u32, Vec<u64>)>;

/// The layouts as the compositor sends them.
pub fn modifiers(bytes: &[u8]) -> Vec<u64> {
    bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|bytes| u64::from_ne_bytes(*bytes))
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
fn add(params: &ZwpLinuxBufferParamsV1, shared: &Shared) {
    let modifier = shared.modifier();
    params.add(
        shared.fd(),
        0,
        shared.offset(),
        shared.stride(),
        (modifier >> 32) as u32,
        modifier as u32,
    );
}

/// Keeps a one-shot export paired with the parameters used to create its buffer.
pub struct Offer<P = ZwpLinuxBufferParamsV1, S = Shared> {
    params: P,
    shared: S,
}

impl<P: PartialEq, S> Offer<P, S> {
    fn resolve<B>(
        pending: &mut Option<Self>,
        params: &P,
        response: Result<B, ()>,
        size: Option<(u32, u32)>,
        size_of: impl FnOnce(&S) -> (u32, u32),
    ) -> Option<Result<(S, B), ()>> {
        let offer = pending.take_if(|offer| &offer.params == params)?;
        match response {
            Ok(buffer) if Some(size_of(&offer.shared)) == size => Some(Ok((offer.shared, buffer))),
            Ok(_) => None,
            Err(()) => Some(Err(())),
        }
    }
}

impl Offer {
    pub fn new<D>(
        dmabuf: &ZwpLinuxDmabufV1,
        handle: &QueueHandle<D>,
        index: usize,
        shared: Shared,
        fourcc: u32,
    ) -> Option<Self>
    where
        D: Dispatch<ZwpLinuxBufferParamsV1, usize> + 'static,
    {
        let (width, height) = shared.size();
        let width = i32::try_from(width).ok()?;
        let height = i32::try_from(height).ok()?;
        let params = dmabuf.create_params(handle, index);
        add(&params, &shared);
        // An immediate refusal would disconnect the lock's Wayland connection.
        params.create(width, height, fourcc, Flags::empty());
        Some(Self { params, shared })
    }

    pub fn size(&self) -> (u32, u32) {
        self.shared.size()
    }

    pub fn event(
        pending: &mut Option<Self>,
        params: &ZwpLinuxBufferParamsV1,
        event: Event,
        size: Option<(u32, u32)>,
    ) -> Option<Result<SharedBuffer, ()>> {
        let response = match event {
            Event::Created { buffer } => Ok(BufferGuard(buffer)),
            Event::Failed => Err(()),
            _ => return None,
        };
        let resolved = Self::resolve(pending, params, response, size, Shared::size);
        params.destroy();
        resolved.map(|result| {
            result.map(|(shared, buffer)| SharedBuffer {
                shared,
                buffer,
                lease: None,
            })
        })
    }
}

struct BufferGuard(WlBuffer);

impl Drop for BufferGuard {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

/// An image on the GPU the compositor captures into, which the frontend draws as it is.
pub struct SharedBuffer {
    pub(super) shared: Shared,
    pub(super) lease: Option<Lease>,
    buffer: BufferGuard,
}

impl SharedBuffer {
    pub fn size(&self) -> (u32, u32) {
        self.shared.size()
    }

    pub fn modifier(&self) -> u64 {
        self.shared.modifier()
    }

    pub fn generation(&self) -> u64 {
        self.shared.generation()
    }

    pub fn is_free(&self) -> bool {
        self.lease.as_ref().is_none_or(Lease::is_free)
    }

    pub fn is_poisoned(&self) -> bool {
        self.lease.as_ref().is_some_and(Lease::is_poisoned)
    }

    pub fn new_pair<D>(
        dmabuf: &ZwpLinuxDmabufV1,
        size: (u32, u32),
        fourcc: u32,
        modifiers: &[u64],
        handle: &QueueHandle<D>,
        wake: &Waker,
    ) -> Option<[Self; 2]>
    where
        D: Dispatch<ZwpLinuxBufferParamsV1, ()> + Dispatch<WlBuffer, ()> + 'static,
    {
        let width = i32::try_from(size.0).ok()?;
        let height = i32::try_from(size.1).ok()?;
        let [first, second] = super::make_pair(size, fourcc, modifiers)?;
        let wrap = |shared: Shared| {
            let params = dmabuf.create_params(handle, ());
            add(&params, &shared);
            let buffer = params.create_immed(width, height, fourcc, Flags::empty(), handle, ());
            params.destroy();
            Self {
                shared,
                buffer: BufferGuard(buffer),
                lease: Some(Lease::new(Some(wake.clone()))),
            }
        };
        Some([wrap(first), wrap(second)])
    }

    pub(super) fn into_shared(self) -> Shared {
        self.shared
    }

    pub(super) fn buffer(&self) -> &WlBuffer {
        &self.buffer.0
    }
}

#[cfg(test)]
#[path = "dmabuf_test.rs"]
mod tests;
