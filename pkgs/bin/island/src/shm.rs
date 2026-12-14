//! Shared memory the compositor copies pixels into, such as a window's or a screen's, or shows
//! them from.

use std::{
    fs::File,
    os::fd::{AsFd, AsRawFd, FromRawFd},
    ptr::NonNull,
};

use wayland_client::{
    Dispatch, QueueHandle,
    protocol::{
        wl_buffer::WlBuffer,
        wl_shm::{self, WlShm},
        wl_shm_pool::WlShmPool,
    },
};

/// Mapped, so what was copied is read where it lies.
pub struct Buffer {
    map: NonNull<u8>,
    length: usize,
    pub buffer: WlBuffer,
    pub size: (u32, u32),
    pub format: wl_shm::Format,
}

impl Buffer {
    pub fn new<D>(
        shm: &WlShm,
        (width, height): (u32, u32),
        format: wl_shm::Format,
        handle: &QueueHandle<D>,
    ) -> Option<Self>
    where
        D: Dispatch<WlShmPool, ()> + Dispatch<WlBuffer, ()> + 'static,
    {
        let stride = width.checked_mul(4)?;
        let length = stride.checked_mul(height)?;
        let pool_size = i32::try_from(length).ok()?;
        // A new descriptor, which the file then owns.
        let fd = unsafe { libc::memfd_create(c"island-capture".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 {
            return None;
        }
        let file = unsafe { File::from_raw_fd(fd) };
        file.set_len(u64::from(length)).ok()?;
        // Unmapped as the buffer is dropped.
        let map = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                length as usize,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if map == libc::MAP_FAILED {
            return None;
        }
        let map = NonNull::new(map.cast::<u8>())?;
        let pool = shm.create_pool(file.as_fd(), pool_size, handle, ());
        let buffer = pool.create_buffer(
            0,
            width as i32,
            height as i32,
            stride as i32,
            format,
            handle,
            (),
        );
        pool.destroy();
        Some(Self {
            map,
            length: length as usize,
            buffer,
            size: (width, height),
            format,
        })
    }

    /// Blue first, as shared memory has it.
    pub fn pixels(&self) -> &[u8] {
        // The mapping is `length` bytes and lives as long as the buffer.
        unsafe { std::slice::from_raw_parts(self.map.as_ptr(), self.length) }
    }

    pub fn pixels_mut(&mut self) -> &mut [u8] {
        // As in `pixels`, and nothing else has it while this does.
        unsafe { std::slice::from_raw_parts_mut(self.map.as_ptr(), self.length) }
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        self.buffer.destroy();
        // Mapped by `new` with this length.
        unsafe { libc::munmap(self.map.as_ptr().cast(), self.length) };
    }
}
