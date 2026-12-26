//! The pop-ups as pieces of the island's glass: what each holds is laid out once, then painted
//! wherever the stage has its glass, cut to it. One on its way out keeps showing what it held.

use std::{cell::Cell, collections::HashMap, path::Path, time::Instant};

use super::state::Island;
use crate::{
    bar::{DROPDOWN_CHECK, DROPDOWN_CHEVRON},
    components::pieces::WIDEST,
    glyphs::Glyphs,
    gpu::{
        blocks::Blocks,
        node::{Layouts, Node, Painting, div, moving},
        paint::Painter,
        panel::{Built, Floating},
        renderer::Gpu,
    },
    merge,
    stage::{COLLAPSED_LAYER, COUNT_H, COUNT_W, Panel, SURFACE_W, Shape, Wanted},
    theme::SUBTEXT0,
    ui::SMALL_SIZE,
};

/// What a piece holds, as last laid out.
pub(super) struct Kept {
    node: Node,
    layouts: Layouts,
}

/// A whole even number of pixels, so both its sides rest on them round the middle.
fn whole((w, h): (f32, f32)) -> Shape {
    Shape {
        w: (w / 2.0).ceil() * 2.0,
        h: h.ceil(),
    }
}

impl Island {
    /// Has the pieces follow the pop-ups, asking for them again once they changed, and paints them
    /// where they are now.
    #[tracing::instrument(level = "trace", skip_all)]
    pub(super) fn refresh_pieces(&mut self, glyphs: &Glyphs, painter: &mut Painter, gpu: &Gpu) {
        let layer = Panel::Popups.layer();
        if self.stage.stance().centered() {
            if !self.stage.pieces.is_empty() {
                self.stage.pieces.clear();
                self.built.remove(&layer);
            }
            self.pieces.clear();
            return;
        }
        let showing = self.stage.in_pieces();
        if !showing && self.stage.pieces.is_empty() {
            if !self.pieces.is_empty() {
                self.pieces.clear();
                self.built.remove(&layer);
            }
            return;
        }
        let now = self.shown_at;
        if self.stage.pieces.is_alone() != self.stage.fullscreen {
            self.pieces_rest = false;
            if let Some(shape) = self.stage.pieces.stand_alone(self.stage.fullscreen) {
                self.stage.morph.w.reset(shape.w);
                self.stage.morph.h.reset(shape.h);
            }
            if showing && !self.stage.fullscreen {
                self.stage.morph.layers[COLLAPSED_LAYER].reset(0.0);
            }
        }
        if self.stage.fullscreen && (showing || self.stage.pieces.is_standing()) {
            self.stage.folding = true;
        }
        let fresh = showing && self.outdated(glyphs);
        let nothing = HashMap::new();
        let before = self
            .texts
            .get(&layer)
            .filter(|_| self.built.contains_key(&layer))
            .unwrap_or(&nothing);
        let mut painting = Painting {
            painter,
            gpu,
            scale: self.scale,
            owner: self.owner(),
            built: Built::default(),
            offsets: &self.offsets,
            holder_rect: [0.0; 4],
            lighting: None,
            before,
            path: 0,
            align: 0.0,
            paints: 0,
            still: false,
            full: None,
            area: None,
            list: None,
        };
        if fresh {
            self.stage.lent.borrow_mut().clear();
            self.refreshed = now;
            let redraw = Cell::new(None);
            let pieces = self.stage.popup_pieces(glyphs, &redraw);
            self.redraw_at = redraw.get().map(|after| Instant::now() + after);
            let mut blocks = Blocks {
                painting: &mut painting,
                popovers: Vec::new(),
                prompt: None,
                island_w: self.stage.morph.w.value(),
                sliding: false,
                chosen: HashMap::new(),
                cramped: HashMap::new(),
                collapsing: Vec::new(),
                grow: None,
                chevron: glyphs.get(DROPDOWN_CHEVRON).map(Path::to_path_buf),
                check: glyphs.get(DROPDOWN_CHECK).map(Path::to_path_buf),
            };
            let mut wanted = Vec::with_capacity(pieces.len());
            for piece in pieces {
                let node = div()
                    .col()
                    .when_some(piece.width, Node::w)
                    .max_w(WIDEST)
                    .p(piece.pad)
                    .children(blocks.all(piece.blocks, &piece.id))
                    .named(&piece.id);
                let mut layouts = self
                    .pieces
                    .remove(&piece.id)
                    .map(|kept| kept.layouts)
                    .unwrap_or_default();
                // How tall it is follows from how it wraps, once its width is settled.
                let across = whole(blocks.painting.measure_kept(&node, None, &mut layouts));
                let node = node.w(across.w);
                let size = whole(blocks.painting.measure_kept(&node, None, &mut layouts));
                wanted.push(Wanted {
                    key: piece.id.clone(),
                    size,
                    queues: piece.queues,
                });
                self.pieces.insert(
                    piece.id,
                    Kept {
                        node: node.w(size.w).h(size.h),
                        layouts,
                    },
                );
            }
            self.stage.pieces.sync(&wanted, now);
            self.wanted = wanted;
        } else if !showing && self.stage.pieces.is_standing() {
            self.stage.pieces.sync(&[], now);
            self.wanted.clear();
        }
        let morph = &self.stage.morph;
        let settled =
            self.stage.pieces.is_settled() && morph.w.is_settled() && morph.h.is_settled();
        if !fresh && settled && self.pieces_rest {
            return;
        }
        self.pieces_rest = settled;
        self.stage.pieces.pose(Shape {
            w: self.stage.morph.w.value(),
            h: self.stage.morph.h.value(),
        });
        let scale = self.scale;
        let middle = SURFACE_W / 2.0;
        let snapped = |value: f32| (value * scale).round() / scale;
        for view in self.stage.pieces.views() {
            let [left, top, right, bottom] = view.clip;
            let Some(kept) = self.pieces.get_mut(&view.key) else {
                continue;
            };
            if view.opacity <= 0.001 || right <= left || bottom <= top {
                continue;
            }
            let at = (middle + view.at.0, view.at.1);
            let origin = (snapped(at.0), snapped(at.1));
            let off = (at.0 - origin.0, at.1 - origin.1);
            let clip = [
                middle + left - off.0,
                top - off.1,
                middle + right - off.0,
                bottom - off.1,
            ];
            let countdowns = painting.built.countdowns.len();
            let (from, to) = painting.paint_within(
                &kept.node,
                origin,
                (view.opacity, clip),
                view.gone,
                &mut kept.layouts,
            );
            for countdown in &mut painting.built.countdowns[countdowns..] {
                countdown.shift(off);
            }
            painting.built.floating.push(Floating { from, to, off });
        }
        if let Some(count) = self.stage.pieces.count() {
            let words = div()
                .w(COUNT_W)
                .h(COUNT_H)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    moving(format!("+{} more", count.count))
                        .text_size(SMALL_SIZE)
                        .color(SUBTEXT0),
                )
                .named("pieces-count");
            let at = (middle + count.at.0, count.at.1);
            let origin = (snapped(at.0), snapped(at.1));
            let off = (at.0 - origin.0, at.1 - origin.1);
            let [left, top, right, bottom] = count.clip;
            let clip = [
                middle + left - off.0,
                top - off.1,
                middle + right - off.0,
                bottom - off.1,
            ];
            let (from, to) = painting.paint_within(
                &words,
                origin,
                (count.opacity, clip),
                true,
                &mut Layouts::default(),
            );
            painting.built.floating.push(Floating { from, to, off });
        }
        let mut built = painting.built;
        built.width = SURFACE_W;
        self.pieces.retain(|key, _| {
            self.stage.pieces.holds(key) || self.wanted.iter().any(|one| one.key == *key)
        });
        self.adopt(layer, built);
    }

    /// The pieces' glass on the surface.
    pub(super) fn placed_glass(&self) -> Vec<merge::Piece> {
        if self.stage.pieces.is_empty() {
            return Vec::new();
        }
        let top = self.look.top;
        self.stage
            .pieces
            .glass()
            .iter()
            .map(|piece| {
                let [x, y, w, h] = piece.rect;
                merge::Piece {
                    rect: [SURFACE_W / 2.0 + x, top + y, w, h],
                    ..*piece
                }
            })
            .collect()
    }

    /// Where the pieces answer the pointer, those between them left open.
    pub(super) fn piece_holes(&self) -> Vec<[f32; 4]> {
        if !self.stage.in_pieces() {
            return Vec::new();
        }
        let place = |[left, top, right, bottom]: [f32; 4]| {
            [
                SURFACE_W / 2.0 + left,
                self.look.top + top,
                right - left,
                bottom - top,
            ]
        };
        let count = self.stage.pieces.count().map(|count| {
            let (x, y) = count.at;
            [x, y, x + COUNT_W, y + COUNT_H]
        });
        self.stage
            .pieces
            .views()
            .iter()
            .filter(|view| !view.gone)
            .map(|view| view.clip)
            .chain(count)
            .map(place)
            .filter(|[_, _, w, h]| *w > 0.0 && *h > 0.0)
            .collect()
    }
}
