//! The raised glass the password field and the song sit on.

use super::pen::paint;
use crate::{
    gpu::Sprite,
    theme::{CRUST, TEXT},
};

pub const POWER: f32 = 4.0;

/// `rect` as glass with `radius` corners, `shown` of it there, on a screen `k` times the size it
/// is meant for.
pub fn draw(rect: [f32; 4], radius: f32, shown: f32, k: f32, out: &mut Vec<Sprite>) {
    if shown < 0.004 {
        return;
    }
    let radius = radius.min(rect[2] / 2.0).min(rect[3] / 2.0);
    let shade = |alpha: f32| [0.0, 0.0, 0.0, alpha * shown];
    let curved = |mut shadow: Sprite| {
        shadow.params[2] = POWER;
        shadow
    };
    out.push(curved(Sprite::drop_shadow(
        rect,
        shade(0.333),
        radius,
        6.0 * k,
        2.0 * k,
    )));
    out.push(Sprite::shape(
        rect,
        paint(CRUST, 0.302 * shown),
        radius,
        POWER,
    ));
    out.push(Sprite::shape(rect, paint(TEXT, 0.122 * shown), radius, POWER).fading_down(0.58));
    out.push(Sprite::ring(rect, paint(TEXT, 0.149 * shown), radius, POWER).lined(k));
    out.push(curved(Sprite::inner_shadow(
        rect,
        [0.2 * shown; 4],
        radius,
        0.35 * k,
        k,
    )));
}
