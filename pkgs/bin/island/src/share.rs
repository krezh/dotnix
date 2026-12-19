//! Images on the GPU that workers fill and the frontend draws as they are, scaled as they are
//! drawn: shared with the compositor through dma-buf, so a window's capture goes from one GPU
//! buffer to another and never passes through memory island reads, or uploaded from pixels a
//! worker has. The frontend makes them, [`offer`]ing how.

pub mod dmabuf;
pub mod frame;
pub mod shm;

use std::{
    any::Any,
    io::{self, ErrorKind},
    os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd, OwnedFd},
    sync::{
        Arc, LazyLock, Mutex, PoisonError, RwLock, RwLockReadGuard,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use rustix::event::{PollFd, PollFlags};

use crate::{sync::lock, wake::Waker};

/// `DRM_FORMAT_ARGB8888` and `DRM_FORMAT_XRGB8888`: four bytes a pixel, blue first in memory.
pub const ARGB8888: u32 = 0x3432_5241;
pub const XRGB8888: u32 = 0x3432_5258;

struct LeaseState {
    holds: AtomicUsize,
    poisoned: AtomicBool,
    wake: Option<Waker>,
}

pub struct Lease {
    state: Arc<LeaseState>,
}

impl Lease {
    pub fn new(wake: Option<Waker>) -> Self {
        Self {
            state: Arc::new(LeaseState {
                holds: AtomicUsize::new(0),
                poisoned: AtomicBool::new(false),
                wake,
            }),
        }
    }

    pub fn is_free(&self) -> bool {
        // Observe the last guard's release before checking whether it poisoned the slot.
        self.state.holds.load(Ordering::Acquire) == 0 && !self.is_poisoned()
    }

    pub fn is_poisoned(&self) -> bool {
        self.state.poisoned.load(Ordering::Acquire)
    }

    pub fn acquire(&self) -> LeaseGuard {
        self.state.holds.fetch_add(1, Ordering::AcqRel);
        LeaseGuard {
            state: Arc::clone(&self.state),
        }
    }
}

pub struct LeaseGuard {
    state: Arc<LeaseState>,
}

impl LeaseGuard {
    pub fn poison(&self) {
        self.state.poisoned.store(true, Ordering::Release);
    }

    pub fn waker(&self) -> Option<Waker> {
        self.state.wake.clone()
    }
}

impl Clone for LeaseGuard {
    fn clone(&self) -> Self {
        self.state.holds.fetch_add(1, Ordering::AcqRel);
        Self {
            state: Arc::clone(&self.state),
        }
    }
}

impl Drop for LeaseGuard {
    fn drop(&mut self) {
        if self.state.holds.fetch_sub(1, Ordering::AcqRel) == 1
            && let Some(wake) = &self.state.wake
        {
            wake.wake();
        }
    }
}

/// Issued only after the frame is ready and its write fence has signaled.
pub struct Access(Option<LeaseGuard>);

impl Access {
    pub fn into_lease(self) -> Option<LeaseGuard> {
        self.0
    }
}

pub trait Exported: Send + Sync {
    fn import(&self, access: Access) -> Result<Image, String>;
}

/// One shared image: what the compositor is told of it, and the frontend's own hold on it.
pub struct Shared {
    fd: OwnedFd,
    stride: u32,
    offset: u32,
    modifier: u64,
    size: (u32, u32),
    generation: u64,
    backing: Box<dyn Exported>,
}

impl Shared {
    pub fn new(
        fd: OwnedFd,
        stride: u32,
        offset: u32,
        modifier: u64,
        size: (u32, u32),
        generation: u64,
        backing: Box<dyn Exported>,
    ) -> Self {
        Self {
            fd,
            stride,
            offset,
            modifier,
            size,
            generation,
            backing,
        }
    }

    fn fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }

    fn stride(&self) -> u32 {
        self.stride
    }

    fn offset(&self) -> u32 {
        self.offset
    }

    pub fn modifier(&self) -> u64 {
        self.modifier
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
}

/// What the frontend draws an image from.
pub type Image = Arc<dyn Any + Send + Sync>;

/// How the frontend makes images.
pub trait Maker: Send + Sync {
    /// An image of `size` in the DRM format `fourcc`, laid out in one of `modifiers`, shared with
    /// the compositor; none when the device cannot share.
    fn make(&self, size: (u32, u32), fourcc: u32, modifiers: &[u64]) -> Option<Shared>;

    /// An image of `size` holding `pixels`, four bytes each, blue first.
    fn upload(&self, size: (u32, u32), pixels: &[u8]) -> Option<Image>;

    fn poll(&self);
}

struct Published {
    generation: u64,
    maker: Option<Box<dyn Maker>>,
}

static PUBLISHED: RwLock<Published> = RwLock::new(Published {
    generation: 0,
    maker: None,
});
static NEXT_DEVICE_ID: AtomicU64 = AtomicU64::new(1);
static WAITING: LazyLock<Mutex<Vec<Box<dyn Fn() + Send + Sync>>>> = LazyLock::new(Mutex::default);

fn published() -> RwLockReadGuard<'static, Published> {
    PUBLISHED.read().unwrap_or_else(PoisonError::into_inner)
}

pub fn next_device_id() -> u64 {
    NEXT_DEVICE_ID.fetch_add(1, Ordering::Relaxed)
}

pub fn generation() -> u64 {
    published().generation
}

/// The frontend says how it makes images, once its device is open, and again on a new device.
pub fn offer(generation: u64, maker: Box<dyn Maker>) {
    {
        let mut current = PUBLISHED.write().unwrap_or_else(PoisonError::into_inner);
        current.generation = generation;
        current.maker = Some(maker);
    }
    for offered in lock(&WAITING).iter() {
        offered();
    }
}

/// Calls `offered` once the frontend has offered, at once if it has.
pub fn on_offer(offered: impl Fn() + Send + Sync + 'static) {
    let mut waiting = lock(&WAITING);
    let ready = can_make();
    waiting.push(Box::new(offered));
    if ready && let Some(last) = waiting.last() {
        last();
    }
}

/// Whether the frontend has offered yet; until it has, no image can be made.
pub fn can_make() -> bool {
    published().maker.is_some()
}

pub fn make(size: (u32, u32), fourcc: u32, modifiers: &[u64]) -> Option<Shared> {
    published().maker.as_ref()?.make(size, fourcc, modifiers)
}

pub fn make_pair(size: (u32, u32), fourcc: u32, modifiers: &[u64]) -> Option<[Shared; 2]> {
    let current = published();
    let maker = current.maker.as_ref()?;
    let first = maker.make(size, fourcc, modifiers)?;
    let second = maker.make(size, fourcc, modifiers)?;
    if first.generation != second.generation {
        return None;
    }
    Some([first, second])
}

pub fn upload(size: (u32, u32), pixels: &[u8]) -> Option<(Image, u64)> {
    let current = published();
    let image = current.maker.as_ref()?.upload(size, pixels)?;
    Some((image, current.generation))
}

pub fn poll() {
    if let Some(maker) = published().maker.as_ref() {
        maker.poll();
    }
}

/// `struct dma_buf_export_sync_file`.
#[repr(C)]
struct ExportSyncFile {
    flags: u32,
    fd: i32,
}

#[repr(C)]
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

/// `DMA_BUF_IOCTL_EXPORT_SYNC_FILE`: `_IOWR('b', 2, struct dma_buf_export_sync_file)`.
const EXPORT_SYNC_FILE: u64 = 0xC008_6202;
const SYNC_IOC_FILE_INFO: u64 = 0xC038_3E04;
/// The fence waits for whatever writes, before a read.
const SYNC_READ: u32 = 1;
const WRITTEN_WITHIN: Duration = Duration::from_millis(1000);

fn validate_sync_status(status: i32) -> Result<(), String> {
    if status > 0 {
        Ok(())
    } else if status == 0 {
        Err("dma-buf sync fence is still active".to_owned())
    } else {
        Err(format!("dma-buf sync fence signaled error ({status})"))
    }
}

fn check_sync_file_status(fd: BorrowedFd<'_>, deadline: Instant) -> Result<(), String> {
    loop {
        let mut info = SyncFileInfo {
            name: [0; 32],
            status: 0,
            flags: 0,
            num_fences: 0,
            pad: 0,
            sync_fence_info: 0,
        };
        // Zero fences requests only the header, so the kernel writes no trailing array.
        #[expect(unsafe_code)]
        let asked = unsafe {
            libc::ioctl(
                fd.as_raw_fd(),
                SYNC_IOC_FILE_INFO as libc::Ioctl,
                &raw mut info,
            )
        };
        if asked != 0 {
            let error = io::Error::last_os_error();
            if error.kind() == ErrorKind::Interrupted && Instant::now() < deadline {
                continue;
            }
            return Err(format!("cannot inspect dma-buf sync fence status: {error}"));
        }
        return validate_sync_status(info.status);
    }
}

fn wait_readable(fd: &impl AsFd, deadline: Instant) -> Result<(), String> {
    let mut waiting = [PollFd::new(fd, PollFlags::IN)];
    let ready = crate::time::poll_until(&mut waiting, deadline)
        .map_err(|error| format!("poll failed waiting for dma-buf write: {error}"))?;
    if ready == 0 {
        return Err("timed out waiting for dma-buf write".to_owned());
    }
    let events = waiting[0].revents();
    if events.intersects(PollFlags::ERR | PollFlags::HUP | PollFlags::NVAL) {
        return Err("dma-buf sync fence failed".to_owned());
    }
    if !events.contains(PollFlags::IN) {
        return Err("dma-buf sync fence did not signal readability".to_owned());
    }
    Ok(())
}

fn wait_written(fd: &OwnedFd) -> Result<(), String> {
    let deadline = Instant::now() + WRITTEN_WITHIN;
    let fence = loop {
        let mut export = ExportSyncFile {
            flags: SYNC_READ,
            fd: -1,
        };
        // The ioctl fills this fixed-size header and transfers a fresh fd only on success.
        #[expect(unsafe_code)]
        let asked = unsafe {
            libc::ioctl(
                fd.as_raw_fd(),
                EXPORT_SYNC_FILE as libc::Ioctl,
                &raw mut export,
            )
        };
        if asked != 0 {
            let error = io::Error::last_os_error();
            if error.kind() == ErrorKind::Interrupted && Instant::now() < deadline {
                continue;
            }
            return Err(format!("cannot export dma-buf sync file: {error}"));
        }
        if export.fd < 0 {
            return Err("dma-buf sync file export returned invalid fd".to_owned());
        }
        #[expect(unsafe_code)]
        break unsafe { OwnedFd::from_raw_fd(export.fd) };
    };
    wait_readable(&fence, deadline)?;
    check_sync_file_status(fence.as_fd(), deadline)
}

#[cfg(test)]
#[path = "share_test.rs"]
mod tests;
