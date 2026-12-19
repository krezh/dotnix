use super::vaapi::{empty_video_frame, frame_dimensions};
use anyhow::{Context, Result};
use arrayvec::ArrayVec;
use drm::buffer::DrmFourcc;
use ffmpeg_next::{format::Pixel, frame};
use ffmpeg_sys_next::{AV_HWFRAME_MAP_WRITE, AVDRMFrameDescriptor, AVPixelFormat, av_hwframe_map};
use std::os::fd::{BorrowedFd, RawFd};

/// Only an FFmpeg mapping, not a descriptor supplied by a caller, can lend file descriptors.
pub(crate) struct Dmabuf {
    _mapping: frame::Video,
    layout: Layout,
}

struct Layout {
    width: i32,
    height: i32,
    format: u32,
    objects: ArrayVec<RawFd, 4>,
    planes: ArrayVec<Plane, 4>,
}

pub(crate) struct Plane {
    object_index: usize,
    pub offset: u32,
    pub pitch: u32,
    pub modifier: u64,
}

impl Dmabuf {
    pub(super) fn export(surface: &frame::Video, pixel: Pixel) -> Result<Self> {
        let mut mapping = empty_video_frame()?;
        mapping.set_format(Pixel::DRM_PRIME);
        // FFmpeg retains the surface and owns the exported object fds until the mapping drops.
        #[expect(unsafe_code)]
        let (format, data) = unsafe {
            let mapped = mapping.as_mut_ptr();
            let result = av_hwframe_map(mapped, surface.as_ptr(), AV_HWFRAME_MAP_WRITE as i32);
            anyhow::ensure!(
                result == 0,
                "Failed to export VA-API frame: {}",
                ffmpeg_next::Error::from(result)
            );
            ((*mapped).format, (*mapped).data[0])
        };
        validate_drm_mapping(format, data)?;
        // A successful DRM PRIME export stores its descriptor in data[0].
        #[expect(unsafe_code)]
        let descriptor = unsafe { &*data.cast::<AVDRMFrameDescriptor>() };
        let layout = validate_dmabuf(descriptor, surface.width(), surface.height(), pixel)?;
        Ok(Self {
            _mapping: mapping,
            layout,
        })
    }

    pub(crate) fn dimensions(&self) -> (i32, i32) {
        (self.layout.width, self.layout.height)
    }

    pub(crate) fn format(&self) -> u32 {
        self.layout.format
    }

    fn object_fd(&self, index: usize) -> BorrowedFd<'_> {
        // The layout is immutable and came from this still-live mapping.
        #[expect(unsafe_code)]
        unsafe {
            BorrowedFd::borrow_raw(self.layout.objects[index])
        }
    }

    pub(crate) fn uniform_modifier(&self) -> bool {
        self.layout.uniform_modifier()
    }

    pub(crate) fn planes(&self) -> impl Iterator<Item = (BorrowedFd<'_>, &Plane)> {
        self.layout
            .planes
            .iter()
            .map(|plane| (self.object_fd(plane.object_index), plane))
    }

    pub(super) fn distinct_objects(&self) -> impl Iterator<Item = BorrowedFd<'_>> {
        self.layout
            .distinct_indices()
            .map(|index| self.object_fd(index))
    }
}

impl Layout {
    fn uniform_modifier(&self) -> bool {
        self.planes
            .iter()
            .all(|plane| plane.modifier == self.planes[0].modifier)
    }

    fn distinct_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.objects
            .iter()
            .enumerate()
            .filter_map(|(index, fd)| (!self.objects[..index].contains(fd)).then_some(index))
    }
}

fn pixel_matches_drm_fourcc(format: Pixel, fourcc: u32) -> bool {
    matches!(
        (format, DrmFourcc::try_from(fourcc)),
        (Pixel::BGRZ, Ok(DrmFourcc::Xrgb8888)) | (Pixel::BGRA, Ok(DrmFourcc::Argb8888))
    )
}

fn validate_drm_mapping(format: i32, data: *const u8) -> Result<()> {
    anyhow::ensure!(
        format == AVPixelFormat::AV_PIX_FMT_DRM_PRIME as i32,
        "Expected a DRM PRIME mapping"
    );
    anyhow::ensure!(
        !data.is_null() && data.cast::<AVDRMFrameDescriptor>().is_aligned(),
        "Missing or misaligned DRM frame descriptor"
    );
    Ok(())
}

fn validate_dmabuf(
    descriptor: &AVDRMFrameDescriptor,
    width: u32,
    height: u32,
    pixel: Pixel,
) -> Result<Layout> {
    let (width, height) = frame_dimensions(width, height)?;
    anyhow::ensure!(
        descriptor.nb_layers == 1,
        "Multi-layer DMA-BUF is unsupported"
    );
    let layer = &descriptor.layers[0];
    anyhow::ensure!(
        pixel_matches_drm_fourcc(pixel, layer.format),
        "Exported DMA-BUF layer format {:#x} does not match the encoder capture format",
        layer.format
    );
    let nb_objects =
        usize::try_from(descriptor.nb_objects).context("Invalid DMA-BUF object count")?;
    anyhow::ensure!(
        (1..=descriptor.objects.len()).contains(&nb_objects),
        "DMA-BUF object count {nb_objects} out of range"
    );
    let mut objects = ArrayVec::new();
    for object in &descriptor.objects[..nb_objects] {
        anyhow::ensure!(object.fd >= 0, "DMA-BUF object fd is negative");
        objects.push(object.fd);
    }
    let nb_planes = usize::try_from(layer.nb_planes).context("Invalid DMA-BUF plane count")?;
    anyhow::ensure!(
        (1..=layer.planes.len()).contains(&nb_planes),
        "DMA-BUF plane count {nb_planes} out of range"
    );
    let mut planes = ArrayVec::new();
    for plane in &layer.planes[..nb_planes] {
        let object_index =
            usize::try_from(plane.object_index).context("Invalid DMA-BUF plane object index")?;
        anyhow::ensure!(
            object_index < nb_objects,
            "DMA-BUF plane object index {object_index} exceeds {nb_objects}"
        );
        let offset =
            u32::try_from(plane.offset).context("DMA-BUF plane offset out of u32 range")?;
        let pitch = u32::try_from(plane.pitch).context("DMA-BUF plane pitch out of u32 range")?;
        anyhow::ensure!(pitch > 0, "DMA-BUF plane pitch must be positive");
        planes.push(Plane {
            object_index,
            offset,
            pitch,
            modifier: descriptor.objects[object_index].format_modifier,
        });
    }
    Ok(Layout {
        width,
        height,
        format: layer.format,
        objects,
        planes,
    })
}

#[cfg(test)]
#[forbid(unsafe_code)]
#[path = "dmabuf_test.rs"]
mod tests;
