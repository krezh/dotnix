use std::{
    cell::Cell,
    collections::HashMap,
    path::Path,
    time::{Duration, Instant},
};

use super::{
    sizes::SHADOW_BELOW,
    state::{Growing, Island},
};
use crate::{
    bar::{DROPDOWN_CHECK, DROPDOWN_CHEVRON},
    components::input::PAD_X,
    features::{self},
    glyphs::Glyphs,
    gpu::{
        blocks::{Blocks, Opens, chip_label, chip_look, field_look},
        node::{Layouts, Painting, div, glyph},
        paint::Painter,
        panel::{self, BODY, Built, DROP, Easing},
        records,
        renderer::Gpu,
    },
    math::color,
    panel::{Block, SharedString},
    panels,
    spring::Spring,
    stage::{
        CONTENT_IN, CONTENT_OUT, Mode, PANEL_ROOM, Panel, SHAPE_SPRING, SURFACE_H, SURFACE_W,
        Shape, glide,
    },
    theme::{ACCENT, OVERLAY2},
    ui::{CONTROL_RADIUS, STRIP_PAD},
};

const SHADOW_SIDE: f32 = 45.0;
const POPOVER_MARGIN: f32 = 8.0;
const FILL_EPSILON: f32 = 0.001;
const FOLLOW_SLACK: f32 = 24.0;
/// How long after starting, and between panels, the island waits idle before laying out a panel
/// never yet opened.
const WARM_AFTER: Duration = Duration::from_secs(3);
const WARM_GAP: Duration = Duration::from_millis(50);

/// The most a panel can take on a screen `screen_h` tall, `top` above the island.
fn panel_room(view: &crate::panel::PanelView, screen_h: f32, top: f32) -> (f32, f32) {
    (
        view.room().unwrap_or(0.0).clamp(
            PANEL_ROOM - 2.0 * SHADOW_SIDE,
            SURFACE_W - 2.0 * SHADOW_SIDE,
        ),
        screen_h.min(SURFACE_H) - top - SHADOW_BELOW,
    )
}

impl Island {
    /// When the island, idle and closed, next lays out a panel never yet opened.
    pub(super) fn warm_at(&self) -> Option<Instant> {
        let idle = self.stage.mode == Mode::Collapsed && !self.dirty && self.last_frame.is_none();
        let pending = self.warm.as_ref().is_none_or(|warm| !warm.is_empty());
        (idle && pending).then(|| {
            let after = self
                .warmed_at
                .map_or(self.started + WARM_AFTER, |at| at + WARM_GAP);
            after.max(self.drew_at + WARM_GAP)
        })
    }

    /// Lays out one panel never yet opened, unseen, so the text, glyphs and icons it needs are
    /// made before it first opens rather than on its first frame. Whether one was.
    #[tracing::instrument(level = "trace", skip_all)]
    pub fn warm_next(&mut self, glyphs: &Glyphs, painter: &mut Painter, gpu: &Gpu) -> bool {
        if self.warm_at().is_none_or(|at| at > Instant::now()) {
            return false;
        }
        let features = &self.stage.features;
        let warm = self.warm.get_or_insert_with(|| {
            features
                .iter()
                .map(|feature| Panel::Feature(feature.name()))
                .chain([Panel::Dashboard, Panel::Devices])
                .collect()
        });
        let Some(panel) = warm.pop() else {
            return false;
        };
        self.warmed_at = Some(Instant::now());
        self.lay_out_unseen(panel, glyphs, painter, gpu);
        true
    }

    fn lay_out_unseen(&mut self, panel: Panel, glyphs: &Glyphs, painter: &mut Painter, gpu: &Gpu) {
        let redraw = Cell::new(None);
        let lent = self.stage.lent.borrow().clone();
        let view = match panel {
            Panel::Dashboard => Some(panels::dashboard(self.stage.dashboard(glyphs, &redraw))),
            Panel::Devices => Some(panels::devices(self.stage.devices(glyphs, &redraw), glyphs)),
            Panel::Feature(name) => self.stage.feature_panel(name, glyphs, &redraw),
            Panel::Popups => None,
        };
        *self.stage.lent.borrow_mut() = lent;
        let Some(view) = view else {
            return;
        };
        let offsets = HashMap::new();
        let nothing = HashMap::new();
        let mut painting = Painting {
            painter,
            gpu,
            scale: self.scale,
            owner: self.owner(),
            built: Built::default(),
            offsets: &offsets,
            holder_rect: [0.0; 4],
            lighting: None,
            before: &nothing,
            path: 0,
            align: 0.0,
            paints: 0,
            still: false,
            full: None,
            area: None,
            list: None,
        };
        let max = panel_room(&view, self.screen_h, self.look.top);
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
        let fixed = match panel {
            Panel::Feature(name) => self
                .stage
                .feature_panel_size(name)
                .or_else(|| features::panel_size(name)),
            _ => None,
        };
        let (mut measured, mut kept) = <(Layouts, Layouts)>::default();
        let node = match fixed {
            Some((w, h)) => div()
                .w(w)
                .h(h)
                .child(blocks.panel(view, w, (w, h)).named(BODY)),
            None => {
                let panel = blocks.panel(view, 0.0, max).named(BODY);
                let (width, _) = blocks.painting.measure_kept(&panel, None, &mut measured);
                panel.w(width)
            }
        };
        painting.paint_kept(&node, None, (0.0, 0.0), &mut kept);
    }

    #[tracing::instrument(level = "trace", skip_all)]
    pub(super) fn refresh_panel(&mut self, glyphs: &Glyphs, painter: &mut Painter, gpu: &Gpu) {
        let Mode::Open(panel) = self.stage.mode else {
            return;
        };
        if self.stage.in_pieces() || !self.outdated(glyphs) {
            return;
        }
        self.stage.lent.borrow_mut().clear();
        self.refreshed = self.shown_at;
        self.redraw.set(None);
        let describe = tracing::trace_span!("describe").entered();
        let view = match panel {
            Panel::Dashboard => Some(panels::dashboard(
                self.stage.dashboard(glyphs, &self.redraw),
            )),
            Panel::Devices => Some(panels::devices(
                self.stage.devices(glyphs, &self.redraw),
                glyphs,
            )),
            Panel::Feature(name) => self.stage.feature_panel(name, glyphs, &self.redraw),
            Panel::Popups => self.stage.popups(glyphs, &self.redraw),
        };
        drop(describe);
        self.redraw_at = self.redraw.get().map(|after| Instant::now() + after);
        let view = view.unwrap_or_else(panels::empty);
        let key = view.key();
        let frozen = self.stage.morph.frozen[panel.layer()]
            .filter(|(frozen, _)| *frozen == key)
            .map(|(_, shape)| shape);
        let at_end = self.active_built().is_none_or(|built| {
            built.scrolling.iter().all(|area| {
                area.key != BODY
                    || area.reach - self.offsets.get(&area.key).copied().unwrap_or(0.0)
                        < FOLLOW_SLACK
            })
        });
        if at_end && !self.wheels.contains_key(BODY) && view.blocks.iter().any(Block::follows_end) {
            self.offsets.insert(BODY.into(), f32::MAX);
        }
        let following: Vec<SharedString> = self.active_built().map_or_else(Vec::new, |built| {
            built
                .scrolling
                .iter()
                .filter(|area| {
                    area.follows
                        && !self.wheels.contains_key(&area.key)
                        && area.reach - self.offsets.get(&area.key).copied().unwrap_or(area.reach)
                            < FOLLOW_SLACK
                })
                .map(|area| area.key.clone())
                .collect()
        });
        for key in following {
            self.offsets.insert(key, f32::MAX);
        }
        let (mut measured, mut kept) = self.layouts.remove(&panel.layer()).unwrap_or_default();
        let nothing = HashMap::new();
        let before = self
            .texts
            .get(&panel.layer())
            .filter(|_| self.built.contains_key(&panel.layer()))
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
        let max = panel_room(&view, self.screen_h, self.look.top);
        let mut blocks = Blocks {
            painting: &mut painting,
            popovers: Vec::new(),
            prompt: None,
            island_w: self.stage.morph.w.value(),
            sliding: false,
            chosen: std::mem::take(&mut self.chosen),
            cramped: std::mem::take(&mut self.cramped),
            collapsing: Vec::new(),
            grow: None,
            chevron: glyphs.get(DROPDOWN_CHEVRON).map(Path::to_path_buf),
            check: glyphs.get(DROPDOWN_CHECK).map(Path::to_path_buf),
        };
        let fixed = match panel {
            Panel::Feature(name) => self
                .stage
                .feature_panel_size(name)
                .or_else(|| features::panel_size(name)),
            _ => None,
        };
        let node = match fixed.map(|(w, h)| Shape { w, h }).or(frozen) {
            Some(shape) => div()
                .w(shape.w)
                .h(shape.h)
                .child(blocks.panel(view, shape.w, (shape.w, shape.h)).named(BODY)),
            None => {
                let panel = blocks.panel(view, 0.0, max).named(BODY);
                let (width, _) = blocks.painting.measure_kept(&panel, None, &mut measured);
                panel.w(width)
            }
        };
        let popovers = blocks.popovers;
        let prompt = blocks.prompt;
        let sliding = blocks.sliding;
        let grow = blocks.grow.take();
        self.chosen = blocks.chosen;
        self.cramped = blocks.cramped;
        let collapsing = blocks.collapsing;
        painting.still = grow.is_some();
        let (width, mut height) = painting.paint_kept(&node, None, (0.0, 0.0), &mut kept);
        if let Some(prompt) = prompt {
            let (_, tall) =
                painting.paint(&records::prompt(prompt, (width, height)), None, (0.0, 0.0));
            height = height.max(tall);
        }
        let mut refits = false;
        for (id, wide) in collapsing {
            let anchors = &painting.built.anchors;
            let Some(chip) = anchors.get(&panel::opener_anchor(&id)).copied() else {
                continue;
            };
            let beside = anchors.get(&panel::beside_anchor(&id)).copied();
            let cramped = panel::is_cramped(chip, beside, wide);
            refits |= cramped != self.cramped.insert(id, cramped).unwrap_or(true);
        }
        painting.built.above = Some(painting.built.sprites.len());
        for popover in popovers {
            let Some(anchor) = painting.built.anchors.get(&popover.anchor).copied() else {
                continue;
            };
            let scrolls = painting
                .built
                .scrolled_anchors
                .get(&popover.anchor)
                .map(|(area, _)| *area);
            painting.built.rebuilds(scrolls);
            let hits = painting.built.hits.len();
            if popover.open {
                painting.built.hits.push(panel::Hit {
                    rect: [0.0, 0.0, width, height],
                    on_click: Some(popover.on_toggle),
                    immediate: true,
                    blocks: true,
                    ..panel::Hit::default()
                });
            }
            let list = match popover.opens {
                Opens::Chip(..) => popover.list.min_w(anchor[2]),
                Opens::Under | Opens::Field { .. } => popover.list,
            };
            let (list_w, list_h) = painting.measure(&list, None);
            let ends = anchor[0] + anchor[2] - list_w;
            let (wanted, top) = match popover.opens {
                Opens::Under => (ends, anchor[1] + anchor[3] + DROP),
                Opens::Chip(..) => (anchor[0] + (anchor[2] - list_w) / 2.0, anchor[1]),
                Opens::Field { .. } => (ends + STRIP_PAD, anchor[1] - STRIP_PAD),
            };
            let left = wanted
                .clamp(
                    POPOVER_MARGIN,
                    (width - list_w - POPOVER_MARGIN).max(POPOVER_MARGIN),
                )
                .round();
            let from = painting.built.sprites.len();
            let row_hits = painting.built.hits.len();
            painting.paint(&list, None, (left, top.round()));
            let rows = (from, painting.built.sprites.len());
            let rect = [left, top.round(), list_w, list_h];
            let row_hits = if popover.open {
                painting.built.reaches.push(rect);
                (row_hits, painting.built.hits.len())
            } else {
                painting.built.hits.truncate(hits);
                (0, 0)
            };
            let drops = matches!(popover.opens, Opens::Under);
            let (label, (rest, rest_radius, rest_depth), glide) = match popover.opens {
                Opens::Under => (None, chip_look(false), None),
                Opens::Chip(words, strip) => {
                    let opens = glyphs.get(DROPDOWN_CHEVRON).map(Path::to_path_buf);
                    let label = chip_label(words, strip, (anchor[2], anchor[3]), opens);
                    (Some(label), chip_look(strip), None)
                }
                Opens::Field {
                    glyph: mark,
                    sends,
                    lit,
                    wrong,
                } => {
                    let side = mark.as_ref().map_or(0.0, |(_, side)| *side);
                    let from = anchor[0] + (anchor[2] - side) / 2.0;
                    let by = if sends {
                        rect[0] + rect[2] - STRIP_PAD - (anchor[0] + anchor[2])
                    } else {
                        rect[0] + STRIP_PAD + PAD_X - from
                    };
                    let label = div()
                        .w(anchor[2])
                        .h(anchor[3])
                        .flex()
                        .items_center()
                        .justify_center()
                        .children(mark.map(|(path, side)| glyph(path, side, OVERLAY2)));
                    let tint = color(if lit { ACCENT } else { OVERLAY2 });
                    let glide = panel::Glide {
                        by,
                        stays: !sends,
                        tint,
                        inset: STRIP_PAD,
                        lead: if sends { 0.0 } else { PAD_X + side + 4.0 },
                    };
                    (Some(label), field_look(lit, wrong), Some(glide))
                }
            };
            if let Some(label) = label {
                let hits = painting.built.hits.len();
                painting.paint(&label, None, (anchor[0], anchor[1]));
                painting.built.hits.truncate(hits);
            }
            let radius = if glide.is_some() {
                CONTROL_RADIUS + STRIP_PAD
            } else {
                CONTROL_RADIUS
            };
            let key = popover.anchor;
            painting.built.surfaces.push(panel::Surface {
                key: key.clone(),
                open: popover.open,
                drops,
                anchor,
                rect,
                rest,
                rest_radius,
                rest_depth,
                radius,
                glide,
                rows,
                label: (rows.1, painting.built.sprites.len()),
                chip: painting.built.anchored.get(&key).copied(),
                hits: row_hits,
                live: false,
            });
        }
        let mut built = painting.built;
        self.layouts.insert(panel.layer(), (measured, kept));
        built.grow = grow;
        self.stale = sliding || refits;
        // Laid out again on the next frame, so once one view has passed to the next it is laid
        // out without the passing, rather than waiting for something else to draw.
        if sliding || refits {
            self.dirty = true;
        }
        built.width = width.ceil();
        built.height = height.ceil();
        let shape = Shape {
            w: built.width,
            h: built.height,
        };
        self.stage.morph.frozen[panel.layer()] = Some((key, shape));
        self.adopt(panel.layer(), built);
    }

    /// What is open has to be laid out again, which it is once this has said so.
    pub(super) fn outdated(&mut self, glyphs: &Glyphs) -> bool {
        let changed = std::mem::take(&mut self.changed);
        std::mem::take(&mut self.stale)
            || changed
                .iter()
                .any(|name| self.stage.shows_feature(name, glyphs))
    }

    /// Shows `built` on `layer` from now on, what eases, rises or grows in it carrying on from
    /// what showed there before.
    pub(super) fn adopt(&mut self, layer: usize, mut built: Built) {
        if self.stage.active_layer() == Some(layer)
            && built.hits.iter().any(|hit| {
                matches!(
                    hit.on_rows,
                    Some(crate::components::search::RowScroll::Smooth { moving: true, .. })
                )
            })
        {
            self.reenter = true;
        }
        for area in &built.scrolling {
            // The wheel carries on from where its owner scrolled it.
            if area.fixed {
                self.offsets.insert(area.key.clone(), area.painted);
            } else if let Some(offset) = self.offsets.get_mut(&area.key) {
                *offset = offset.min(area.reach);
            }
        }
        built.rescroll(&self.offsets);
        let now = Instant::now();
        for countdown in &built.countdowns {
            self.countdowns.entry(countdown.key.clone()).or_insert(now);
        }
        self.texts.insert(layer, std::mem::take(&mut built.texts));
        for surface in &mut built.surfaces {
            let growing = self
                .growing
                .entry(surface.key.clone())
                .or_insert_with(Growing::new);
            let [left, _, width, _] = surface.anchor;
            if growing.open || growing.grown.value().abs() > 0.01 {
                growing.left.retarget(left, SHAPE_SPRING);
                growing.width.retarget(width, SHAPE_SPRING);
            } else {
                growing.left.reset(left);
                growing.width.reset(width);
            }
            if growing.open != surface.open {
                growing.open = surface.open;
                let (to, config) = if surface.open {
                    (1.0, CONTENT_IN)
                } else {
                    (0.0, CONTENT_OUT)
                };
                growing.grown.retarget(to, SHAPE_SPRING);
                growing.revealed.retarget(to, config);
            }
            surface.live = growing.is_live();
        }
        let risen = self.rises.entry(layer).or_default();
        risen.retain(|key, _| built.rises.iter().any(|rise| rise.key == *key));
        for rise in &built.rises {
            risen.entry(rise.key).or_insert_with(|| {
                if panel::stays(&built, rise) {
                    return Spring::new(1.0, CONTENT_IN, FILL_EPSILON);
                }
                let mut spring = Spring::new(0.0, CONTENT_IN, FILL_EPSILON);
                if rise.delay.is_zero() {
                    spring.retarget(1.0, CONTENT_IN);
                } else {
                    spring.retarget_at(1.0, CONTENT_IN, Instant::now() + rise.delay);
                }
                spring
            });
        }
        let shown = self.built.contains_key(&layer);
        let held = self.held.as_ref().map(|grip| grip.rect);
        let springs = self.eases.entry(layer).or_default();
        springs.retain(|key, _| built.eases.iter().any(|ease| ease.key == *key));
        for ease in &built.eases {
            match springs.get_mut(&ease.key) {
                Some(spring) if shown && (held.is_none() || ease.follows != held) => {
                    match ease.easing {
                        Easing::Edge { right: far } | Easing::Down { bottom: far }
                            if ease.value != spring.target() =>
                        {
                            let leads = (ease.value > spring.value()) == far;
                            spring.retarget(ease.value, glide(leads));
                        }
                        Easing::Edge { .. } | Easing::Down { .. } => {}
                        _ => spring.retarget(ease.value, ease.config),
                    }
                }
                Some(spring) => spring.reset(ease.value),
                None => {
                    springs.insert(ease.key, Spring::new(ease.value, ease.config, FILL_EPSILON));
                }
            }
        }
        self.built.insert(layer, built);
    }
}
