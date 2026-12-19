//! Pixel buffer utilities

use super::Rect;
use crate::capture::buffer::{CapturedImage, PixelFormat};

pub fn dim_argb(image: &CapturedImage, opacity: f64) -> CapturedImage {
    let keep = ((1.0 - opacity.clamp(0.0, 1.0)) * 255.0).round() as u32;
    let dim = |channel: u8| (channel as u32 * keep / 255) as u8;
    let stride = image.width * 4;
    let mut dimmed = vec![0; stride as usize * image.height as usize];

    for (src, dst) in image
        .data
        .chunks_exact(image.stride as usize)
        .zip(dimmed.chunks_exact_mut(stride as usize))
    {
        for (&pixel, out) in src
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dst.as_chunks_mut::<4>().0)
        {
            let [b, g, r, a] = image.format.bgra(pixel);
            *out = [dim(b), dim(g), dim(r), a];
        }
    }

    CapturedImage {
        data: dimmed.into(),
        stride,
        format: PixelFormat::Argb8888,
        width: image.width,
        height: image.height,
    }
}

pub fn blit(dst: &mut [u8], dst_stride: usize, src: &CapturedImage, rect: Rect) {
    let src_stride = src.stride as usize;
    let row_bytes = rect.width.max(0) as usize * 4;
    let x_bytes = rect.x.max(0) as usize * 4;
    let start_y = rect.y.max(0) as usize;
    let end_y = start_y + rect.height.max(0) as usize;

    for row in start_y..end_y {
        let dst_start = row * dst_stride + x_bytes;
        let src_start = row * src_stride + x_bytes;
        let (Some(dst_row), Some(src_row)) = (
            dst.get_mut(dst_start..dst_start + row_bytes),
            src.data.get(src_start..src_start + row_bytes),
        ) else {
            break;
        };
        if src.format == PixelFormat::Argb8888 {
            dst_row.copy_from_slice(src_row);
        } else {
            for (&pixel, out) in src_row
                .as_chunks::<4>()
                .0
                .iter()
                .zip(dst_row.as_chunks_mut::<4>().0)
            {
                *out = src.format.bgra(pixel);
            }
        }
    }
}
