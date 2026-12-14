//! Draws a feature's [`Rim`] as the island's own bottom or top edge: a length for each thing it
//! tracks, the ends fading into the corners, and light spreading into the glass over the current
//! one.

use super::{renderer::Sprite, widget::tinted};
use crate::{
    rim::{Edge, Rim, Tone},
    theme::{RED, TEXT},
};

const THICK: f32 = 2.0;
const GAP: f32 = 4.0;
/// How far in from each end the rim takes to come up to full strength.
const FADE: f32 = 14.0;
/// How much of its length it keeps as it hides, drawn in toward its middle.
const HIDDEN_SPAN: f32 = 0.6;
const FAINT_ALPHA: u8 = 0x2e;
const BRIGHT_ALPHA: u8 = 0x73;
const HUE_ALPHA: u8 = 0x73;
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
    let (edge, y) = match rim.edge {
        Edge::Bottom => (bottom, bottom - THICK),
        Edge::Top => (body[1], body[1]),
    };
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
            Tone::Hue(color) => tinted(color, HUE_ALPHA),
        };
        line(&mut out, (left + from, left + to), (left, right), y, tone);
        if length.tone == Tone::Alarm {
            out.push(rise(
                (left + from, left + to),
                edge,
                tinted(RED, ALARM_RISE_ALPHA).map(|channel| channel * alarm),
            ));
        }
    }

    let lit_by = |paint: [f32; 4]| paint.map(|channel| channel * rim.lit);
    if rim.lit > 0.001
        && let Some((from, to)) = lit(&shares, width, rim.light)
    {
        let (from, to) = (left + from, left + to);
        let color = rim.light_color;
        out.push(rise((from, to), edge, lit_by(tinted(color, RISE_ALPHA))));
        out.push(Sprite::glow(
            [
                from - HALO,
                y - HALO,
                to - from + 2.0 * HALO,
                THICK + 2.0 * HALO,
            ],
            lit_by(tinted(color, LIGHT_HALO_ALPHA)),
            THICK / 2.0,
            HALO,
        ));
        line(
            &mut out,
            (from, to),
            (left, right),
            y,
            lit_by(tinted(color, 0xff)),
        );
        let core = (to - from) * 0.3;
        line(
            &mut out,
            (from + core, to - core),
            (left, right),
            y,
            lit_by(tinted(TEXT, LIGHT_CORE_ALPHA)),
        );
    }

    out.into_iter()
        .map(|sprite| sprite.within(clip).faded(opacity))
        .collect()
}

/// Light spreading into the glass from the rim on `edge` over `from` to `to`, full strength for
/// [`RISE_CORE`] in from it and gone [`RISE`] past that.
fn rise((from, to): (f32, f32), edge: f32, color: [f32; 4]) -> Sprite {
    let reach = RISE + RISE_CORE;
    Sprite::glow(
        [
            from - RISE,
            edge - reach,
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
    if to - from <= 0.0 {
        return;
    }
    out.push(
        Sprite::shape([from, y, to - from, THICK], color, THICK / 2.0, 2.0)
            .fading_across(ends, FADE),
    );
}

#[cfg(test)]
#[path = "rim_test.rs"]
mod tests;
