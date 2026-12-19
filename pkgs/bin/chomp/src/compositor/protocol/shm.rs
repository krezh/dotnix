//! Shared memory operations for Wayland buffer management

use anyhow::{Context, Result};
use memmap2::{Mmap, MmapOptions};
use nix::errno::Errno;
use nix::fcntl::{FcntlArg, SealFlag, fcntl};
use nix::sys::memfd::{MFdFlags, memfd_create};
use nix::unistd::ftruncate;
use std::os::fd::{AsFd, OwnedFd};
use std::time::{Duration, Instant};
use wayland_client::{
    QueueHandle,
    protocol::{wl_shm::WlShm, wl_shm_pool::WlShmPool},
};

use super::screencopy::CaptureState;

/// One fixed-size memfd shared with the compositor for a single capture.
pub(super) struct CaptureShm {
    fd: OwnedFd,
    size: i32,
}

impl CaptureShm {
    pub(super) fn new(size: i32) -> Result<Self> {
        anyhow::ensure!(size > 0, "SHM buffer size must be positive");
        let fd = memfd_create(
            c"chomp-capture",
            MFdFlags::MFD_CLOEXEC | MFdFlags::MFD_ALLOW_SEALING,
        )?;
        ftruncate(&fd, size.into())?;
        fcntl(
            &fd,
            FcntlArg::F_ADD_SEALS(SealFlag::F_SEAL_SHRINK | SealFlag::F_SEAL_GROW),
        )?;
        Ok(Self { fd, size })
    }

    pub(super) fn create_pool(&self, shm: &WlShm, qh: &QueueHandle<CaptureState>) -> WlShmPool {
        shm.create_pool(self.fd.as_fd(), self.size, qh, ())
    }

    /// Refuses to expose pixels while a writable shared mapping still exists.
    pub(super) fn into_pixels(
        self,
        deadline: Instant,
        sync: impl FnOnce() -> Result<()>,
    ) -> Result<Mmap> {
        let mut sync = Some(sync);
        let mut delay = Duration::from_micros(100);
        loop {
            let result = fcntl(
                &self.fd,
                FcntlArg::F_ADD_SEALS(SealFlag::F_SEAL_WRITE | SealFlag::F_SEAL_SEAL),
            );
            match result {
                Ok(_) => break,
                Err(Errno::EBUSY) if Instant::now() < deadline => {
                    if let Some(sync) = sync.take() {
                        sync()?;
                    } else {
                        // A render thread can defer munmap beyond the Wayland sync callback.
                        std::thread::sleep(
                            delay.min(deadline.saturating_duration_since(Instant::now())),
                        );
                        delay = (delay * 2).min(Duration::from_millis(5));
                    }
                }
                Err(error) => {
                    return Err(error).context("Failed to seal the captured buffer against writes");
                }
            }
        }
        MmapOptions::new()
            .len(self.size as usize)
            .map_if_safe(&self.fd)
            .context("Failed to map the captured buffer")
    }
}

#[cfg(test)]
#[path = "shm_test.rs"]
mod tests;
