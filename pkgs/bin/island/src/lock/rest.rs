//! What of the bar does not fly: a picture of it with what does cut out, fading in its place.

use std::time::{Duration, Instant};

use super::item::{ITEMS, send};
use crate::{
    gpu::{Gpu, Painter, Sprite},
    math::mix,
    portrait::{Portrait, Shot},
    spring::Spring,
    stage::{CONTENT_IN, CONTENT_OUT},
};

const WORKSPACES: &str = "workspaces";
/// How small the workspaces get as they go.
const SHRINKS_TO: f32 = 0.6;

/// `rects` without `hole`.
fn without(rects: Vec<[f32; 4]>, hole: [f32; 4]) -> Vec<[f32; 4]> {
    let [left, top, w, h] = hole;
    let (right, bottom) = (left + w, top + h);
    rects
        .into_iter()
        .flat_map(|[x, y, w, h]| {
            let (end, foot) = (x + w, y + h);
            if left >= end || right <= x || top >= foot || bottom <= y {
                return vec![[x, y, w, h]];
            }
            let (from, to) = (top.max(y), bottom.min(foot));
            [
                [x, y, w, from - y],
                [x, to, w, foot - to],
                [x, from, left - x, to - from],
                [right, from, end - right, to - from],
            ]
            .into_iter()
            .filter(|[_, _, w, h]| *w > 0.01 && *h > 0.01)
            .collect()
        })
        .collect()
}

pub struct Rest {
    name: String,
    shot: Option<Shot>,
    /// Counts the pictures, as each is kept by name.
    made: u32,
    strips: Vec<[f32; 4]>,
    workspaces: Option<[f32; 4]>,
    shown: Spring,
}

impl Rest {
    pub fn new(output: &str) -> Self {
        Self {
            name: output.to_owned(),
            shot: None,
            made: 0,
            strips: Vec::new(),
            workspaces: None,
            shown: Spring::new(1.0, CONTENT_IN, 0.002),
        }
    }

    /// Takes the picture out of `portrait`, if it has one.
    pub fn take(&mut self, portrait: &mut Portrait, scale: f32) {
        let Some(shot) = portrait.shot.take() else {
            return;
        };
        let whole = |[x, y, w, h]: [f32; 4], by: f32| {
            let left = ((x - by) * scale).round() / scale;
            let top = ((y - by) * scale).round() / scale;
            let right = ((x + w + by) * scale).round() / scale;
            let bottom = ((y + h + by) * scale).round() / scale;
            [left, top, right - left, bottom - top]
        };
        let mut strips = vec![shot.rect];
        for piece in ITEMS.iter().filter_map(|item| item.piece(portrait)) {
            strips = without(strips, whole(piece.rect, 1.0));
        }
        self.workspaces = portrait
            .parts
            .iter()
            .find(|part| part.widget == WORKSPACES)
            .map(|part| whole(part.rect, 0.0));
        if let Some(hole) = self.workspaces {
            strips = without(strips, hole);
        }
        self.strips = strips;
        self.made += 1;
        self.shot = Some(shot);
    }

    pub fn aim(&mut self, on: bool, now: Instant) {
        let (target, config) = if on {
            (0.0, CONTENT_OUT)
        } else {
            (1.0, CONTENT_IN)
        };
        send(&mut self.shown, target, config, Duration::ZERO, now);
    }

    pub fn settle(&mut self) {
        self.shown.reset(self.shown.target());
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        self.shown.advance(dt, now);
    }

    pub fn is_settled(&self) -> bool {
        self.shown.is_settled()
    }

    /// `p` is how far the glass has poured.
    pub fn draw(&self, p: f32, painter: &mut Painter, gpu: &Gpu, out: &mut Vec<Sprite>) {
        let shown = self.shown.value().clamp(0.0, 1.0);
        let (true, Some(shot)) = (shown > 0.002, &self.shot) else {
            return;
        };
        let key = format!("bar-{}-{}", self.name, self.made);
        let [width, height] = shot.size;
        let uv = painter.kept(gpu, key, (width, height), || {
            let mut pixels = shot.pixels.clone();
            crate::picture::swap_red_blue(&mut pixels);
            pixels
        });
        let Some([u, v, across, down]) = uv else {
            return;
        };
        let [left, top, w, h] = shot.rect;
        let part = |rect: [f32; 4]| {
            [
                u + (rect[0] - left) / w * across,
                v + (rect[1] - top) / h * down,
                rect[2] / w * across,
                rect[3] / h * down,
            ]
        };
        out.extend(
            self.strips
                .iter()
                .map(|strip| Sprite::image(*strip, part(*strip), [shown; 4])),
        );
        if let Some(rect) = self.workspaces {
            let [x, y, w, h] = rect;
            let by = mix(1.0, SHRINKS_TO, p);
            let image = Sprite::image([-w / 2.0, -h / 2.0, w, h], part(rect), [shown; 4]);
            out.push(if by > 0.999 {
                image.moved(x + w / 2.0, y + h / 2.0)
            } else {
                image.flown(by, (x + w / 2.0, y + h / 2.0), 0.0)
            });
        }
    }
}

#[cfg(test)]
#[path = "rest_test.rs"]
mod tests;
