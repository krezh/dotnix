use super::dmabuf::Dmabuf;
use anyhow::{Context, Result};
use nix::errno::Errno;
use nix::poll::{PollFd, PollFlags, ppoll};
use std::mem::size_of;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::time::{Duration, Instant};

pub(super) fn wait_written(mapping: &Dmabuf) -> Result<()> {
    let deadline = Instant::now() + DMABUF_SYNC_TIMEOUT;
    for object in mapping.distinct_objects() {
        let fence = export_sync_file(object, deadline)?;
        wait_readable(fence.as_fd(), deadline)?;
        // Readability includes failed writes. Check the same fence after wakeup.
        validate_sync_status(sync_file_status(fence.as_fd(), deadline)?)?;
    }
    Ok(())
}

#[repr(C)]
struct ExportSyncFile {
    flags: u32,
    fd: i32,
}

#[repr(C)]
#[derive(Default)]
struct SyncFileInfo {
    name: [u8; 32],
    status: i32,
    flags: u32,
    num_fences: u32,
    pad: u32,
    sync_fence_info: u64,
}

const _: () = assert!(size_of::<ExportSyncFile>() == 8);
const _: () = assert!(size_of::<SyncFileInfo>() == 56);

const DMA_BUF_IOCTL_EXPORT_SYNC_FILE: libc::Ioctl = libc::_IOWR::<ExportSyncFile>(b'b' as u32, 2);
const SYNC_IOC_FILE_INFO: libc::Ioctl = libc::_IOWR::<SyncFileInfo>(b'>' as u32, 4);
const DMA_BUF_SYNC_READ: u32 = 1;
const DMABUF_SYNC_TIMEOUT: Duration = Duration::from_millis(1000);

fn validate_sync_status(status: i32) -> Result<()> {
    if status > 0 {
        Ok(())
    } else if status == 0 {
        anyhow::bail!("DMA-BUF sync fence is still active");
    } else {
        anyhow::bail!("DMA-BUF sync fence signaled error ({status})");
    }
}

fn retry_interrupted<T>(
    deadline: Instant,
    mut call: impl FnMut() -> nix::Result<T>,
) -> nix::Result<T> {
    loop {
        match call() {
            Err(Errno::EINTR) if Instant::now() < deadline => continue,
            result => return result,
        }
    }
}

fn export_sync_file(fd: BorrowedFd<'_>, deadline: Instant) -> Result<OwnedFd> {
    let raw = retry_interrupted(deadline, || {
        let mut export = ExportSyncFile {
            flags: DMA_BUF_SYNC_READ,
            fd: -1,
        };
        // The mapping keeps this DMA-BUF open throughout the export.
        #[expect(unsafe_code)]
        let result =
            unsafe { libc::ioctl(fd.as_raw_fd(), DMA_BUF_IOCTL_EXPORT_SYNC_FILE, &mut export) };
        Errno::result(result)?;
        Ok(export.fd)
    })
    .context("Failed to export DMA-BUF sync file")?;
    anyhow::ensure!(raw >= 0, "DMA-BUF sync file export returned invalid fd");
    // Only successful export transfers a new descriptor, never the DMA-BUF itself.
    #[expect(unsafe_code)]
    let fence = unsafe { OwnedFd::from_raw_fd(raw) };
    Ok(fence)
}

fn sync_file_status(fd: BorrowedFd<'_>, deadline: Instant) -> Result<i32> {
    retry_interrupted(deadline, || {
        // Zero num_fences requests only the header, even on a retry.
        let mut info = SyncFileInfo::default();
        #[expect(unsafe_code)]
        let result = unsafe { libc::ioctl(fd.as_raw_fd(), SYNC_IOC_FILE_INFO, &mut info) };
        Errno::result(result)?;
        Ok(info.status)
    })
    .context("Failed to inspect DMA-BUF sync fence status")
}

fn wait_readable(fd: BorrowedFd<'_>, deadline: Instant) -> Result<()> {
    let mut waiting = [PollFd::new(fd, PollFlags::POLLIN)];
    match retry_interrupted(deadline, || {
        let remaining = deadline.saturating_duration_since(Instant::now());
        ppoll(&mut waiting, Some(remaining.into()), None)
    }) {
        Ok(0) | Err(Errno::EINTR) => anyhow::bail!("Timed out waiting for DMA-BUF write"),
        Err(error) => return Err(error).context("Poll failed waiting for DMA-BUF write"),
        Ok(_) => {}
    }
    let events = waiting[0]
        .revents()
        .context("Unknown DMA-BUF sync fence events")?;
    anyhow::ensure!(
        !events.intersects(PollFlags::POLLERR | PollFlags::POLLHUP | PollFlags::POLLNVAL),
        "DMA-BUF sync fence failed"
    );
    anyhow::ensure!(
        events.contains(PollFlags::POLLIN),
        "DMA-BUF sync fence did not signal readability"
    );
    Ok(())
}

#[cfg(test)]
#[forbid(unsafe_code)]
#[path = "fence_test.rs"]
mod tests;
