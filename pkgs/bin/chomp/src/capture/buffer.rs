//! Raw image buffer handling and pixel format conversion

use anyhow::{Context, Result};
use memmap2::Mmap;
use wayland_client::protocol::wl_output;

use crate::render::Rect;

pub enum Pixels {
    Owned(Vec<u8>),
    Mapped(Mmap),
}

impl std::ops::Deref for Pixels {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Owned(data) => data,
            Self::Mapped(mapping) => mapping,
        }
    }
}

impl From<Vec<u8>> for Pixels {
    fn from(data: Vec<u8>) -> Self {
        Self::Owned(data)
    }
}

impl From<Mmap> for Pixels {
    fn from(mapping: Mmap) -> Self {
        Self::Mapped(mapping)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    Argb8888,
    Xrgb8888,
    Abgr8888,
    Xbgr8888,
}

impl PixelFormat {
    // Wayland names the high byte first. Cairo ARGB32 uses BGRA bytes on little endian.
    pub(crate) fn bgra(self, [first, green, third, alpha]: [u8; 4]) -> [u8; 4] {
        match self {
            Self::Argb8888 => [first, green, third, alpha],
            Self::Xrgb8888 => [first, green, third, 255],
            Self::Abgr8888 => [third, green, first, alpha],
            Self::Xbgr8888 => [third, green, first, 255],
        }
    }
}

pub struct CapturedImage {
    pub data: Pixels,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub format: PixelFormat,
}

pub struct CopyPlan {
    pub dst_stride: usize,
    pub dst_x: usize,
    pub dst_y: usize,
    pub source: Rect,
    pub source_scale: (f64, f64),
    pub target_scale: f64,
}
impl CapturedImage {
    pub fn new(
        data: impl Into<Pixels>,
        width: u32,
        height: u32,
        stride: u32,
        format: PixelFormat,
    ) -> Result<Self> {
        let data = data.into();
        anyhow::ensure!(width > 0 && height > 0, "Captured image is empty");
        let min_stride = width
            .checked_mul(4)
            .context("Captured image width overflow")?;
        anyhow::ensure!(stride >= min_stride, "Captured image stride is too short");
        let required_bytes = usize::try_from(stride)
            .ok()
            .and_then(|s| usize::try_from(height).ok().and_then(|h| s.checked_mul(h)))
            .context("Captured image size overflow")?;
        anyhow::ensure!(
            data.len() >= required_bytes,
            "Captured image buffer is shorter than its dimensions"
        );
        Ok(Self {
            data,
            width,
            height,
            stride,
            format,
        })
    }

    pub fn normalize(self, transform: wl_output::Transform, y_inverted: bool) -> Result<Self> {
        if transform == wl_output::Transform::Normal && !y_inverted {
            return Ok(self);
        }

        let swaps_axes = matches!(
            transform,
            wl_output::Transform::_90
                | wl_output::Transform::_270
                | wl_output::Transform::Flipped90
                | wl_output::Transform::Flipped270
        );
        let (width, height) = if swaps_axes {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        };
        let stride = width
            .checked_mul(4)
            .context("Normalized image stride overflow")?;
        let byte_len = usize::try_from(stride)
            .ok()
            .and_then(|s| usize::try_from(height).ok().and_then(|h| s.checked_mul(h)))
            .context("Normalized image size overflow")?;
        let mut data = vec![0; byte_len];

        for y in 0..height {
            for x in 0..width {
                let (source_x, mut source_y) =
                    inverse_transform(transform, x, y, self.width, self.height);
                if y_inverted {
                    source_y = self.height - 1 - source_y;
                }
                let source = source_y as usize * self.stride as usize + source_x as usize * 4;
                let destination = y as usize * stride as usize + x as usize * 4;
                data[destination..destination + 4].copy_from_slice(&self.data[source..source + 4]);
            }
        }

        Self::new(data, width, height, stride, self.format)
    }

    pub fn to_rgba(&self) -> Vec<u8> {
        let mut rgba = vec![0; self.width as usize * self.height as usize * 4];
        for y in 0..self.height as usize {
            let source = &self.data
                [y * self.stride as usize..y * self.stride as usize + self.width as usize * 4];
            let destination =
                &mut rgba[y * self.width as usize * 4..(y + 1) * self.width as usize * 4];
            for (source, destination) in source
                .as_chunks::<4>()
                .0
                .iter()
                .zip(destination.as_chunks_mut::<4>().0)
            {
                let [b, g, r, a] = self.format.bgra(*source);
                *destination = [r, g, b, a];
            }
        }
        rgba
    }

    pub fn copy_into(&self, dst: &mut [u8], plan: CopyPlan) {
        let CopyPlan {
            dst_stride,
            dst_x,
            dst_y,
            source,
            source_scale,
            target_scale,
        } = plan;
        let width = (source.width.max(0) as f64 * target_scale).round() as usize;
        let height = (source.height.max(0) as f64 * target_scale).round() as usize;

        for row in 0..height {
            let destination_y = dst_y + row;
            let source_y =
                ((source.y as f64 + row as f64 / target_scale) * source_scale.1).floor() as usize;
            for column in 0..width {
                let destination = destination_y * dst_stride + (dst_x + column) * 4;
                let source_x = ((source.x as f64 + column as f64 / target_scale) * source_scale.0)
                    .floor() as usize;
                let source = source_y * self.stride as usize + source_x * 4;
                if let (Some(destination), Some(source)) = (
                    dst.get_mut(destination..destination + 4),
                    self.data
                        .get(source..)
                        .and_then(|bytes| bytes.first_chunk()),
                ) {
                    destination.copy_from_slice(&self.format.bgra(*source));
                }
            }
        }
    }
}

fn inverse_transform(
    transform: wl_output::Transform,
    x: u32,
    y: u32,
    source_width: u32,
    source_height: u32,
) -> (u32, u32) {
    match transform {
        wl_output::Transform::Normal => (x, y),
        wl_output::Transform::_90 => (y, source_height - 1 - x),
        wl_output::Transform::_180 => (source_width - 1 - x, source_height - 1 - y),
        wl_output::Transform::_270 => (source_width - 1 - y, x),
        wl_output::Transform::Flipped => (source_width - 1 - x, y),
        wl_output::Transform::Flipped90 => (source_width - 1 - y, source_height - 1 - x),
        wl_output::Transform::Flipped180 => (x, source_height - 1 - y),
        wl_output::Transform::Flipped270 => (y, x),
        _ => (x, y),
    }
}

#[cfg(test)]
#[path = "buffer_test.rs"]
mod tests;
