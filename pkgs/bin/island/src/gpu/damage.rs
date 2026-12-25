//! What changed on a surface since its last frame, so the compositor redraws only that.

use wgpu::Rect;

use super::renderer::{MERGED_FILL, MERGED_GLOW, MERGED_SHADOW, Sprite, View};
use crate::merge::MAX_DROPS;

/// Pixels added around what is covered, for edges the shader softens past a sprite's rect.
const PAD: f32 = 2.0;

struct Drawn {
    pixels: [u32; 2],
    covered: Option<Rect<u32>>,
}

/// What one surface's last shown frame covered.
#[derive(Default)]
pub struct Damage {
    last: Option<Drawn>,
}

impl Damage {
    /// What to hand the compositor as changed with a frame `pixels` big covering `covered`; none
    /// means all of it.
    pub fn next(&mut self, covered: Option<Rect<u32>>, pixels: [u32; 2]) -> Vec<Rect<u32>> {
        match self.last.replace(Drawn { pixels, covered }) {
            Some(last) if last.pixels == pixels => last
                .covered
                .filter(|before| Some(*before) != covered)
                .into_iter()
                .chain(covered)
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// What `sprites` cover on a surface `view` describes and `pixels` big, as the shader places them.
pub fn covered(sprites: &[Sprite], view: &View, pixels: [u32; 2]) -> Option<Rect<u32>> {
    let mut low = [f32::INFINITY; 2];
    let mut high = [f32::NEG_INFINITY; 2];
    for sprite in sprites {
        let [left, top, right, bottom] = bounds(sprite, view);
        if right <= left || bottom <= top {
            continue;
        }
        low = [low[0].min(left), low[1].min(top)];
        high = [high[0].max(right), high[1].max(bottom)];
    }
    let edge = |value: f32, axis: usize, round: fn(f32) -> f32, pad: f32| {
        let at = (value + view.shift[axis]) * pixels[axis] as f32 / view.size[axis];
        (round(at) + pad).clamp(0.0, pixels[axis] as f32) as u32
    };
    let (left, top) = (
        edge(low[0], 0, f32::floor, -PAD),
        edge(low[1], 1, f32::floor, -PAD),
    );
    let (right, bottom) = (
        edge(high[0], 0, f32::ceil, PAD),
        edge(high[1], 1, f32::ceil, PAD),
    );
    (right > left && bottom > top).then(|| Rect {
        x: left,
        y: top,
        w: right - left,
        h: bottom - top,
    })
}

fn is_merged(kind: f32) -> bool {
    kind > MERGED_FILL - 0.5 && kind < MERGED_GLOW + 0.5
}

/// Left, top, right and bottom of what `sprite` may touch, as the shader's `vs` and `shade` bound
/// it.
fn bounds(sprite: &Sprite, view: &View) -> [f32; 4] {
    let [x, y, w, h] = sprite.rect;
    let kind = sprite.params[1];
    if is_merged(kind) {
        let mut reach = sprite.clip[1] + 2.0;
        if (kind - MERGED_SHADOW).abs() < 0.5 {
            reach += 3.0 * sprite.clip[2] + sprite.clip[3];
        }
        let [u, v, uw, vh] = sprite.uv;
        let mut low = [x.min(u) - reach, y.min(v) - reach];
        let mut high = [(x + w).max(u + uw) + reach, (y + h).max(v + vh) + reach];
        for drop in view.chain.iter().step_by(2).take(MAX_DROPS) {
            if drop[1] > 0.5 {
                low[0] = low[0].min(drop[0] - reach);
                high[0] = high[0].max(drop[0] + drop[1] + reach);
            }
        }
        let drip = view.chain[2 * MAX_DROPS];
        if drip[2] > 0.01 {
            let spread = drip[2] + reach;
            low = [low[0].min(drip[0] - spread), low[1].min(drip[1] - spread)];
            high = [high[0].max(drip[0] + spread), high[1].max(drip[1] + spread)];
        }
        for [x, y, w, h] in view.pieces.rows.iter().step_by(2).take(view.pieces.count) {
            low = [low[0].min(x - reach), low[1].min(y - reach)];
            high = [high[0].max(x + w + reach), high[1].max(y + h + reach)];
        }
        return [low[0], low[1], high[0], high[1]];
    }
    let mut quad = [x, y, x + w, y + h];
    if sprite.params[3] != 0.0 {
        let middle = [x + w * 0.5, y + h * 0.5];
        let arm = 0.5 * w.hypot(h);
        quad = [
            middle[0] - arm,
            middle[1] - arm,
            middle[0] + arm,
            middle[1] + arm,
        ];
    }
    let [left, top, right, bottom] = sprite.clip;
    [
        quad[0].max(left),
        quad[1].max(top),
        quad[2].min(right),
        quad[3].min(bottom),
    ]
}

#[cfg(test)]
#[path = "damage_test.rs"]
mod tests;
