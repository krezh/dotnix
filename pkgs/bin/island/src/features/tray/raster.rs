//! Tray icons resampled once to the size they are drawn at, as the GPU shrinks images unfiltered.

use std::path::Path;

use image::RgbaImage;

use super::icons::ICON;
use crate::{components::icon::Picture, picture::fitted};

/// Twice the drawn size: sharp on a 2x screen, and a 1x screen halves it evenly.
pub(super) const SIZE: u32 = (ICON * 2.0) as u32;

/// The smallest pixmap at least `SIZE` wide, else the largest, from ARGB32 in network order.
pub(super) fn pixmap(pixmaps: Vec<(i32, i32, Vec<u8>)>) -> Option<Picture> {
    let (width, height, data) = pixmaps
        .into_iter()
        .filter(|(width, height, data)| {
            *width > 0 && *height > 0 && data.len() == (*width as usize) * (*height as usize) * 4
        })
        .min_by_key(|(width, _, _)| (*width < SIZE as i32, width.abs_diff(SIZE as i32)))?;
    let mut bgra = Vec::with_capacity(data.len());
    for [a, r, g, b] in data.as_chunks::<4>().0 {
        bgra.extend_from_slice(&[*b, *g, *r, *a]);
    }
    resampled(RgbaImage::from_raw(width as u32, height as u32, bgra)?)
}

/// A raster icon file, decoded and resampled; vector files are drawn as they are.
pub(super) fn file(path: &Path) -> Option<Picture> {
    let mut buffer = image::open(path).ok()?.into_rgba8();
    crate::picture::swap_red_blue(&mut buffer);
    resampled(buffer)
}

/// Fits the longer side to `SIZE`.
pub(super) fn resampled(buffer: RgbaImage) -> Option<Picture> {
    Some(Picture::pixels(fitted(buffer, SIZE)))
}

#[cfg(test)]
#[path = "raster_test.rs"]
mod tests;
