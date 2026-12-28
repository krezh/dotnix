//! Draws a feature's [`Rim`] as a capped, centered track along the island's bottom or top edge,
//! with a tight halo over the current length and no vertical wash into the bar.

use super::{renderer::Sprite, widget::tinted};
use crate::{
    rim::{Edge, Rim, Tone},
    theme::{RED, TEXT},
};

const THICK: f32 = 1.75;
const TOP_OPEN_THICK: f32 = 2.0;
const GAP: f32 = 6.0;
const MAX_BOTTOM_SEGMENT: f32 = 24.0;
const MAX_TOP_SEGMENT: f32 = 18.0;
const MAX_TOP_OPEN_SEGMENT: f32 = 46.0;
/// Cap the centered track as a fraction of the bar width so many workspaces stay clear of corners.
const MAX_SHARE: f32 = 0.42;
/// How much of its length it keeps as it hides, drawn in toward its middle.
const HIDDEN_SPAN: f32 = 0.65;
const FAINT_ALPHA: u8 = 0x24;
const BRIGHT_ALPHA: u8 = 0x57;
const HUE_ALPHA: u8 = 0x99;
const ALARM_ALPHA: u8 = 0xeb;
const LIGHT_HALO_ALPHA: u8 = 0x66;
const ALARM_HALO_ALPHA: u8 = 0x59;
const HALO: f32 = 2.0;

/// How wide the centered track sits along `body_width` for `shares`, capped per segment and
/// bounded inside the rounded corners.
pub fn track_width(edge: Edge, shares: &[f32], body_width: f32, radius: f32, lit: f32) -> f32 {
    let total: f32 = shares.iter().sum();
    if total <= 0.0 {
        return 0.0;
    }
    let inset = radius * 0.75;
    let available = (body_width - 2.0 * inset)
        .max(0.0)
        .min(body_width * MAX_SHARE);
    let max_segment = match edge {
        Edge::Bottom => MAX_BOTTOM_SEGMENT,
        Edge::Top => {
            MAX_TOP_SEGMENT + (MAX_TOP_OPEN_SEGMENT - MAX_TOP_SEGMENT) * lit / total.max(1.0)
        }
    };
    let desired = total * max_segment + (total - 1.0).max(0.0) * GAP;
    available.min(desired)
}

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
    let shares: Vec<f32> = rim.lengths.iter().map(|length| length.share).collect();
    let full = track_width(rim.edge, &shares, body[2], radius, rim.lit);
    let width = full * (HIDDEN_SPAN + (1.0 - HIDDEN_SPAN) * rim.shown);
    if width <= 0.0 {
        return out;
    }
    let left = body[0] + (body[2] - width) / 2.0;
    let bottom = body[1] + body[3];
    let thick = match rim.edge {
        Edge::Bottom => THICK,
        Edge::Top => THICK + (TOP_OPEN_THICK - THICK) * rim.lit,
    };
    let y = match rim.edge {
        Edge::Bottom => bottom - thick,
        Edge::Top => body[1],
    };
    let clip = [body[0], body[1], body[0] + body[2], bottom];
    let alarm = rim.pulse;
    let focus = rim.focus.clamp(0.0, 1.0);
    let scale = |paint: [f32; 4], factor: f32| paint.map(|channel| channel * factor);

    for (length, (from, to)) in rim.lengths.iter().zip(spans(&shares, width)) {
        if to - from < 0.5 {
            continue;
        }
        let tone = match length.tone {
            Tone::Faint => scale(tinted(TEXT, FAINT_ALPHA), focus),
            Tone::Bright => scale(tinted(TEXT, BRIGHT_ALPHA), focus),
            Tone::Alarm => scale(tinted(RED, ALARM_ALPHA), alarm),
            Tone::Hue(color) => scale(tinted(color, HUE_ALPHA), focus),
        };
        if length.tone == Tone::Alarm {
            halo(
                &mut out,
                (left + from, left + to),
                y,
                thick,
                scale(tinted(RED, ALARM_HALO_ALPHA), alarm),
            );
        }
        line(&mut out, (left + from, left + to), y, thick, tone);
    }

    let lit_strength = rim.lit * focus;
    if lit_strength > 0.001
        && let Some((from, to)) = lit(&shares, width, rim.light)
    {
        let (from, to) = (left + from, left + to);
        let color = rim.light_color;
        halo(
            &mut out,
            (from, to),
            y,
            thick,
            scale(tinted(color, LIGHT_HALO_ALPHA), lit_strength),
        );
        line(
            &mut out,
            (from, to),
            y,
            thick,
            scale(tinted(color, 0xff), lit_strength),
        );
    }

    out.into_iter()
        .map(|sprite| sprite.within(clip).faded(opacity))
        .collect()
}

fn halo(out: &mut Vec<Sprite>, (from, to): (f32, f32), y: f32, thick: f32, color: [f32; 4]) {
    if to - from <= 0.0 {
        return;
    }
    out.push(Sprite::glow(
        [
            from - HALO,
            y - HALO,
            to - from + 2.0 * HALO,
            thick + 2.0 * HALO,
        ],
        color,
        thick / 2.0,
        HALO,
    ));
}

fn line(out: &mut Vec<Sprite>, (from, to): (f32, f32), y: f32, thick: f32, color: [f32; 4]) {
    if to - from <= 0.0 {
        return;
    }
    out.push(Sprite::shape(
        [from, y, to - from, thick],
        color,
        thick / 2.0,
        2.0,
    ));
}

#[cfg(test)]
#[path = "rim_test.rs"]
mod tests;
