//! How an island looks, told to what shows in its place, such as the lock screen.

use std::time::{Duration, Instant};

use super::Island;
use crate::{
    glyphs::Glyphs,
    gpu::{
        paint::Painter,
        renderer::{Gpu, Sprite, View, pieces_of},
        widget::Drawn,
    },
    portrait::{Part, Piece, Portrait, Shot, Wanted},
    stage::{COLLAPSED_LAYER, Mode},
};

/// Room round the glass for what reaches past it.
const MARGIN: f32 = 8.0;
/// Long enough for everything to have come to rest.
const REST: Duration = Duration::from_secs(20);

fn union(rects: impl Iterator<Item = [f32; 4]>) -> Option<[f32; 4]> {
    rects
        .map(|[x, y, w, h]| [x, y, x + w, y + h])
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
        .map(|[left, top, right, bottom]| [left, top, right - left, bottom - top])
}

fn pieces(drawn: &Drawn, (x, y): (f32, f32)) -> Vec<Piece> {
    drawn.pieces.iter().map(|piece| piece.moved(x, y)).collect()
}

impl Island {
    /// How it looks now or, `rested`, closed and once nothing moves any more; its output's name
    /// and windows are for the caller to fill in.
    pub fn portrait(
        &mut self,
        glyphs: &Glyphs,
        painter: &mut Painter,
        gpu: &Gpu,
        wanted: Wanted,
    ) -> Option<Portrait> {
        if !self.configured {
            return None;
        }
        let now = Instant::now();
        if wanted.rested {
            if self.stage.mode != Mode::Collapsed {
                self.set_mode(Mode::Collapsed);
            }
            self.menu = None;
        }
        self.measure_locals(painter);
        self.draw_missing(glyphs, painter, gpu, now);
        self.sync_droplets();
        self.retarget();
        self.aim_flight();
        if wanted.rested {
            let (rest, later) = (REST.as_secs_f32(), now + REST);
            self.stage.advance(rest, later);
            self.stand.advance(rest, later);
            self.bubble.advance(rest, later);
            if let Some(flight) = &mut self.flight {
                flight.advance(rest, later);
            }
            self.retarget();
            self.stage.advance(rest, later);
            self.aim_flight();
        }
        let sprites = self.compose(glyphs, painter, gpu);
        let (dx, dy) = self.stand.shift(self.scale);
        let placed = |[x, y, w, h]: [f32; 4]| [x + dx, y + dy, w, h];
        let body = placed(self.body);
        let drops: Vec<[f32; 4]> = self.bubble.rects().into_iter().map(placed).collect();
        let fade = self.stage.morph.layers[COLLAPSED_LAYER].value();
        let mut parts = Vec::new();
        if fade > 0.5 {
            for (kind, rect) in &self.row {
                let Some(cached) = self.cache.get(kind) else {
                    continue;
                };
                let rect = placed(*rect);
                parts.push(Part {
                    widget: kind.0.to_owned(),
                    rect,
                    pieces: pieces(&cached.drawn, (rect[0], rect[1])),
                });
            }
        }
        for (kind, rect, (x, y)) in self.bubble.carrying() {
            let Some((drawn, _)) = self.carried.get(&kind) else {
                continue;
            };
            parts.push(Part {
                widget: kind.0.to_owned(),
                rect: placed(rect),
                pieces: pieces(drawn, (x + dx, y + dy)),
            });
        }
        let shown = !self.stage.hidden();
        let shot = (wanted.picture && shown)
            .then(|| {
                self.shoot(
                    &sprites[self.content.min(sprites.len())..],
                    body,
                    &drops,
                    gpu,
                )
            })
            .flatten();
        self.frame = sprites;
        self.last_frame = None;
        self.dirty = true;
        Some(Portrait {
            shown,
            body,
            corner: (self.look.corner.0.min(body[3] / 2.0), self.look.corner.1),
            opacity: self.look.opacity,
            border: self.look.border,
            shadow: self.look.shadow,
            drops,
            parts,
            shot,
            ..Portrait::default()
        })
    }

    fn shoot(
        &self,
        content: &[Sprite],
        body: [f32; 4],
        drops: &[[f32; 4]],
        gpu: &Gpu,
    ) -> Option<Shot> {
        let scale = self.scale;
        let [x, y, w, h] = union([body].into_iter().chain(drops.iter().copied()))?;
        let left = ((x - MARGIN) * scale).floor();
        let top = ((y - MARGIN) * scale).floor();
        let size = [
            (((x + w + MARGIN) * scale).ceil() - left).max(1.0) as u32,
            (((y + h + MARGIN) * scale).ceil() - top).max(1.0) as u32,
        ];
        let rect = [
            left / scale,
            top / scale,
            size[0] as f32 / scale,
            size[1] as f32 / scale,
        ];
        let stood = self.stand.view(scale);
        let view = View {
            size: [rect[2], rect[3]],
            shift: [stood.shift[0] - rect[0], stood.shift[1] - rect[1]],
            chain: self.chain,
            pieces: pieces_of(&self.glass),
        };
        let pixels = gpu.picture_of(content, scale, &view, size)?;
        Some(Shot { rect, size, pixels })
    }
}
