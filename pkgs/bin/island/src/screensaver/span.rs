//! Where each screen is in a scene across all of them.

/// A screen's left and top among the others and its size, in logical pixels.
pub type Placed = ((i32, i32), (f32, f32));

/// The part of the scene `own` shows: its left and top there, then the scene's size, in pixels of
/// which it has `scale` for each logical one. A screen without a size is no part of it.
pub fn span(all: impl Iterator<Item = Placed>, own: Placed, scale: f32) -> [f32; 4] {
    let mut ends = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for ((x, y), (w, h)) in all.chain([own]).filter(|(_, (w, h))| *w > 0.0 && *h > 0.0) {
        let (x, y) = (x as f32, y as f32);
        ends = [
            ends[0].min(x),
            ends[1].min(y),
            ends[2].max(x + w),
            ends[3].max(y + h),
        ];
    }
    let [left, top, right, bottom] = ends;
    if left >= right || top >= bottom {
        return [0.0, 0.0, 1.0, 1.0];
    }
    let (x, y) = (own.0.0 as f32, own.0.1 as f32);
    [x - left, y - top, right - left, bottom - top].map(|side| side * scale)
}

#[cfg(test)]
#[path = "span_test.rs"]
mod tests;
