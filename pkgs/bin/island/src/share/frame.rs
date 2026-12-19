//! A capture owns its destination until the compositor returns that exact frame.

#![forbid(unsafe_code)]

use std::time::Duration;

use wayland_client::{Dispatch, QueueHandle};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1::{Event, ExtImageCopyCaptureFrameV1 as Frame},
    ext_image_copy_capture_session_v1::ExtImageCopyCaptureSessionV1 as Session,
};

use super::{Access, Image, dmabuf::SharedBuffer, shm::Buffer, wait_written};

pub enum Target {
    Mapped(Buffer),
    Shared(SharedBuffer),
}

impl Target {
    pub fn size(&self) -> (u32, u32) {
        match self {
            Self::Mapped(buffer) => buffer.size(),
            Self::Shared(buffer) => buffer.size(),
        }
    }
}

struct Guard(Frame);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.destroy();
    }
}

pub struct Pending {
    frame: Guard,
    target: Target,
}

pub enum Captured {
    Mapped(Buffer),
    Shared(Written),
}

/// The compositor has finished writing. GPU access still needs the implicit fence.
pub struct Written(SharedBuffer);

impl Written {
    pub fn size(&self) -> (u32, u32) {
        self.0.size()
    }

    pub fn recycle(self) -> SharedBuffer {
        self.0
    }

    pub fn import_once(self) -> Result<Image, String> {
        let shared = self.0.into_shared();
        wait_written(&shared.fd)?;
        shared.backing.import(Access(None))
    }

    pub fn acquire(self) -> Result<(Image, SharedBuffer), String> {
        let buffer = self.0;
        let lease = buffer.lease.as_ref().ok_or("not a reusable dma-buf")?;
        wait_written(&buffer.shared.fd)?;
        let image = buffer
            .shared
            .backing
            .import(Access(Some(lease.acquire())))?;
        Ok((image, buffer))
    }
}

pub enum Update<T = Captured> {
    Damage,
    Presented(Duration),
    Ready(T),
    Failed,
}

impl Pending {
    pub fn start<D, K>(
        target: Target,
        session: &Session,
        handle: &QueueHandle<D>,
        key: K,
    ) -> Option<Self>
    where
        D: Dispatch<Frame, K> + 'static,
        K: Send + Sync + 'static,
    {
        let (buffer, (width, height)) = match &target {
            Target::Mapped(mapped) => (mapped.buffer(), mapped.size()),
            Target::Shared(shared) if shared.is_free() => (shared.buffer(), shared.size()),
            Target::Shared(_) => return None,
        };
        let width = i32::try_from(width).ok()?;
        let height = i32::try_from(height).ok()?;
        let frame = session.create_frame(handle, key);
        frame.attach_buffer(buffer);
        frame.damage_buffer(0, 0, width, height);
        frame.capture();
        Some(Self {
            frame: Guard(frame),
            target,
        })
    }

    pub fn shared(&self) -> bool {
        matches!(self.target, Target::Shared(_))
    }

    pub fn event(pending: &mut Option<Self>, proxy: &Frame, event: Event) -> Option<Update> {
        dispatch(
            pending,
            |request| &request.frame.0 == proxy,
            event,
            |request| match request.target {
                Target::Mapped(buffer) => Captured::Mapped(buffer),
                Target::Shared(buffer) => Captured::Shared(Written(buffer)),
            },
        )
    }
}

// Only ready returns the destination. Failure, cancellation and timeout drop it unread.
fn dispatch<P, T>(
    pending: &mut Option<P>,
    matches: impl FnOnce(&P) -> bool,
    event: Event,
    finish: impl FnOnce(P) -> T,
) -> Option<Update<T>> {
    if !matches(pending.as_ref()?) {
        return None;
    }
    match event {
        Event::Damage { width, height, .. } if width > 0 && height > 0 => Some(Update::Damage),
        Event::PresentationTime {
            tv_sec_hi,
            tv_sec_lo,
            tv_nsec,
        } => {
            let seconds = (u64::from(tv_sec_hi) << 32) | u64::from(tv_sec_lo);
            Some(Update::Presented(Duration::new(seconds, tv_nsec)))
        }
        Event::Ready => Some(Update::Ready(finish(pending.take()?))),
        Event::Failed { reason } => {
            tracing::debug!(?reason, "the compositor could not capture a frame");
            pending.take();
            Some(Update::Failed)
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "frame_test.rs"]
mod tests;
