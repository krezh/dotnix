//! Draws a feature's [`Rim`] as the island's own bottom edge: a length for each thing it tracks,
//! the ends fading into the corners, and light rising into the glass over the current one.

use super::{renderer::Sprite, widget::tinted};
use crate::{
    rim::{Rim, Tone},
    theme::{BLUE, RED, TEXT},
};

const THICK: f32 = 2.0;
const GAP: f32 = 4.0;
/// How far in from each end the rim takes to come up to full strength.
const FADE: f32 = 14.0;
const SLICE: f32 = 1.0;
/// How much of its length it keeps as it hides, drawn in toward its middle.
const HIDDEN_SPAN: f32 = 0.6;
const FAINT_ALPHA: u8 = 0x2e;
const BRIGHT_ALPHA: u8 = 0x73;
const ALARM_ALPHA: u8 = 0xcc;
const LIGHT_HALO_ALPHA: u8 = 0x99;
const LIGHT_CORE_ALPHA: u8 = 0x59;
const RISE_ALPHA: u8 = 0x59;
const ALARM_RISE_ALPHA: u8 = 0x33;
/// How far the light rises into the glass at full strength, then fades over, spreading as far past
/// its length.
const RISE_CORE: f32 = 6.0;
const RISE: f32 = 12.0;
const HALO: f32 = 3.0;

/// Where each length runs along a track `width` wide, from its start, given how much of a whole
/// length each takes.
pub fn spans(shares: &[f32], width: f32) -> Vec<(f32, f32)> {
    let total: f32 = shares.iter().sum();
    if total <= 0.0 {
        return Vec::new();
    }
    let unit = (width + GAP) / total;
    let mut at = 0.0;
    shares
        .iter()
        .map(|share| {
            let span = (
                at * unit,
                ((at + share) * unit - GAP * share).max(at * unit),
            );
            at += share;
            span
        })
        .collect()
}

/// Where the light runs along that track, its ends counted in lengths from the first.
pub fn lit(shares: &[f32], width: f32, (from, to): (f32, f32)) -> Option<(f32, f32)> {
    let total: f32 = shares.iter().sum();
    if total <= 0.0 {
        return None;
    }
    let unit = (width + GAP) / total;
    let start = from * unit;
    Some((start, (to * unit - GAP).max(start)))
}

/// The rim along `body`, whose corners are `radius` round, `opacity` strong.
pub fn draw(rim: &Rim, body: [f32; 4], radius: f32, opacity: f32) -> Vec<Sprite> {
    let mut out = Vec::new();
    let opacity = opacity * rim.shown;
    if opacity <= 0.001 {
        return out;
    }
    let inset = radius * 0.75;
    let full = body[2] - 2.0 * inset;
    let width = full * (HIDDEN_SPAN + (1.0 - HIDDEN_SPAN) * rim.shown);
    let left = body[0] + inset + (full - width) / 2.0;
    let right = left + width;
    let bottom = body[1] + body[3];
    let y = bottom - THICK;
    let clip = [body[0], body[1], body[0] + body[2], bottom];
    let shares: Vec<f32> = rim.lengths.iter().map(|length| length.share).collect();
    let alarm = rim.pulse;

    for (length, (from, to)) in rim.lengths.iter().zip(spans(&shares, width)) {
        if to - from < 0.5 {
            continue;
        }
        let tone = match length.tone {
            Tone::Faint => tinted(TEXT, FAINT_ALPHA),
            Tone::Bright => tinted(TEXT, BRIGHT_ALPHA),
            Tone::Alarm => tinted(RED, ALARM_ALPHA).map(|channel| channel * alarm),
        };
        line(&mut out, (left + from, left + to), (left, right), y, tone);
        if length.tone == Tone::Alarm {
            out.push(rise(
                (left + from, left + to),
                bottom,
                tinted(RED, ALARM_RISE_ALPHA).map(|channel| channel * alarm),
            ));
        }
    }

    if let Some((from, to)) = lit(&shares, width, rim.light) {
        let (from, to) = (left + from, left + to);
        out.push(rise((from, to), bottom, tinted(BLUE, RISE_ALPHA)));
        out.push(Sprite::glow(
            [
                from - HALO,
                y - HALO,
                to - from + 2.0 * HALO,
                THICK + 2.0 * HALO,
            ],
            tinted(BLUE, LIGHT_HALO_ALPHA),
            THICK / 2.0,
            HALO,
        ));
        line(&mut out, (from, to), (left, right), y, tinted(BLUE, 0xff));
        let core = (to - from) * 0.3;
        line(
            &mut out,
            (from + core, to - core),
            (left, right),
            y,
            tinted(TEXT, LIGHT_CORE_ALPHA),
        );
    }

    out.into_iter()
        .map(|sprite| sprite.within(clip).faded(opacity))
        .collect()
}

/// Light rising into the glass from the rim over `from` to `to`, full strength for
/// [`RISE_CORE`] above it and gone [`RISE`] past that.
fn rise((from, to): (f32, f32), bottom: f32, color: [f32; 4]) -> Sprite {
    let reach = RISE + RISE_CORE;
    Sprite::glow(
        [
            from - RISE,
            bottom - reach,
            to - from + 2.0 * RISE,
            2.0 * reach,
        ],
        color,
        RISE_CORE,
        RISE,
    )
}

/// A stretch of the rim from `from` to `to`, fading out within [`FADE`] of the rim's `ends`.
fn line(out: &mut Vec<Sprite>, (from, to): (f32, f32), ends: (f32, f32), y: f32, color: [f32; 4]) {
    let strength = |x: f32| {
        let t = ((x - ends.0).min(ends.1 - x) / FADE).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let low = (ends.0 + FADE).clamp(from, to);
    let high = (ends.1 - FADE).clamp(low, to);
    if high > low {
        let round = THICK / 2.0;
        let start = if low > from { low - round } else { low };
        let end = if high < to { high + round } else { high };
        out.push(
            Sprite::shape([start, y, end - start, THICK], color, round, 2.0).within([
                low,
                y - THICK,
                high,
                y + 2.0 * THICK,
            ]),
        );
    }
    for (start, end) in [(from, low), (high, to)] {
        let mut x = start;
        while x < end {
            let next = (x + SLICE).min(end);
            let by = strength((x + next) / 2.0);
            out.push(Sprite::shape(
                [x, y, next - x, THICK],
                color.map(|channel| channel * by),
                0.0,
                2.0,
            ));
            x = next;
        }
    }
}

#[cfg(test)]
#[path = "rim_test.rs"]
mod tests;
