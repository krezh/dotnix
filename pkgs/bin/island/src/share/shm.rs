//! Shared memory the compositor copies pixels into, such as a window's or a screen's, or shows
//! them from.

#![forbid(unsafe_code)]

use smithay_client_toolkit::{error::GlobalError, globals::ProvidesBoundGlobal, shm::raw::RawPool};
use wayland_client::{
    Dispatch, QueueHandle,
    protocol::{
        wl_buffer::WlBuffer,
        wl_shm::{self, WlShm},
        wl_surface::WlSurface,
    },
};

struct BoundShm<'a>(&'a WlShm);

impl ProvidesBoundGlobal<WlShm, 1> for BoundShm<'_> {
    fn bound_global(&self) -> Result<WlShm, GlobalError> {
        Ok(self.0.clone())
    }
}

fn layout((width, height): (u32, u32)) -> Option<(i32, i32, i32, usize)> {
    if width == 0 || height == 0 {
        return None;
    }
    let stride = width.checked_mul(4)?;
    let length = stride.checked_mul(height)?;
    let width = i32::try_from(width).ok()?;
    let height = i32::try_from(height).ok()?;
    let stride = i32::try_from(stride).ok()?;
    let _pool_size = i32::try_from(length).ok()?;
    let length = usize::try_from(length).ok()?;
    Some((width, height, stride, length))
}

struct Mapping {
    buffer: WlBuffer,
    pool: RawPool,
    length: usize,
    size: (u32, u32),
    format: wl_shm::Format,
}

impl Drop for Mapping {
    fn drop(&mut self) {
        self.buffer.destroy();
    }
}

/// Mapped, so what was copied is read where it lies.
pub struct Buffer {
    mapping: Mapping,
}

pub struct Attached {
    _mapping: Mapping,
}

impl Buffer {
    pub fn new<D>(
        shm: &WlShm,
        size: (u32, u32),
        format: wl_shm::Format,
        handle: &QueueHandle<D>,
    ) -> Option<Self>
    where
        D: Dispatch<WlBuffer, ()> + 'static,
    {
        let (width, height, stride, length) = layout(size)?;
        let mut pool = RawPool::new(length, &BoundShm(shm)).ok()?;
        let buffer = pool.create_buffer(0, width, height, stride, format, (), handle);
        Some(Self {
            mapping: Mapping {
                buffer,
                pool,
                length,
                size,
                format,
            },
        })
    }

    pub fn size(&self) -> (u32, u32) {
        self.mapping.size
    }

    pub fn format(&self) -> wl_shm::Format {
        self.mapping.format
    }

    /// Blue first, as shared memory has it.
    pub fn pixels(&mut self) -> &[u8] {
        &self.mapping.pool.mmap()[..self.mapping.length]
    }

    pub fn pixels_mut(&mut self) -> &mut [u8] {
        &mut self.mapping.pool.mmap()[..self.mapping.length]
    }

    pub fn attach(self, surface: &WlSurface) -> Attached {
        surface.attach(Some(&self.mapping.buffer), 0, 0);
        Attached {
            _mapping: self.mapping,
        }
    }

    pub(super) fn buffer(&self) -> &WlBuffer {
        &self.mapping.buffer
    }
}

#[cfg(test)]
#[path = "shm_test.rs"]
mod tests;
