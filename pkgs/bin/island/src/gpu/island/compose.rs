use std::time::Instant;

use super::{
    sizes::TIP_DELAY,
    state::{BarPane, Dripped, Island, Placed},
};
use crate::{
    bar::{self, WIDGET_H},
    components::{aura::Part as AuraPart, marquee::TICK},
    config::Widget,
    glyphs::Glyphs,
    gpu::{
        carry::{Home, Mark},
        flight::left_behind,
        fold,
        paint::{Framing, Painter},
        panel::{self},
        renderer::{
            Gpu, MERGED_FILL, MERGED_OUTLINE, MERGED_RIM, NO_CHAIN, Sprite, chain_of, inside,
        },
        rim, tooltip,
        widget::{Tint, sets, tinted},
    },
    math::{color, smoothstep},
    merge::{MAX_DROPS, Merge},
    rim::Edge,
    stage::{COLLAPSED_H, COLLAPSED_LAYER, Mode, SURFACE_W, collapsed_width},
    theme::{SURFACE, SURFACE_BORDER_ALPHA, SURFACE1},
    ui::CONTROL_RADIUS,
};

/// How far the menu hangs from the bar before the rim has faded out under it.
const RIM_MENU_FADE: f32 = 12.0;

impl Island {
    /// How wide the island is once it stops moving.
    pub(super) fn width_goal(&self) -> f32 {
        let folds = self.stage.mode == Mode::Collapsed
            && !self.stage.hidden()
            && !self.stage.fullscreen
            && !self.stage.held.is_settled();
        if folds {
            collapsed_width(self.bar_width(true), self.stage.hovered)
        } else {
            self.stage.morph.w.target()
        }
    }

    #[tracing::instrument(level = "trace", skip_all)]
    pub(super) fn compose(
        &mut self,
        glyphs: &Glyphs,
        painter: &mut Painter,
        gpu: &Gpu,
    ) -> Vec<Sprite> {
        let viewport = SURFACE_W;
        let w = self.stage.morph.w.value();
        let h = self.stage.morph.h.value();
        let top = self.look.top;
        let scale = self.scale;
        let goal = self.width_goal();
        let x = ((viewport - goal) / 2.0 * scale).round() / scale + (goal - w) / 2.0;
        self.body = [x, top, w, h];
        let power = self.look.corner.1;
        let radius = self.body_radius();
        self.glass = self.placed_glass();
        let away = w < 1.0 || h < 1.0;
        let mut sprites = std::mem::take(&mut self.frame);
        sprites.clear();
        self.beaming = false;
        self.bar_behind = None;
        if away {
            self.placed.clear();
            self.bubble.unplace();
            self.chain = NO_CHAIN;
            self.splits.clear();
            self.drip_shape = [0.0; 4];
            if self.glass.is_empty() {
                return sprites;
            }
        }

        self.place_menu(painter);
        let mut body = self.body;
        let strength = self.look.shadow;
        let merge = self.merge(radius);
        self.merge = merge;
        let (reach, _) = self.stand.shift(scale);
        let room = (-reach, viewport + reach);
        let open = !self.stage.resting();
        let shaped = self.bar_shaped();
        let mut chain = if away {
            Vec::new()
        } else {
            self.bubble.chain(body, room, (open, shaped), scale)
        };
        if self.stage.perching() && !chain.is_empty() {
            let left = chain.iter().fold(body[0], |left, split| left.min(split.x));
            let right = chain.iter().fold(body[0] + body[2], |right, split| {
                right.max(split.x + split.width)
            });
            let dx = ((viewport - (left + right)) / 2.0 * scale).round() / scale;
            if dx != 0.0 {
                body[0] += dx;
                self.bubble.shift_view(dx, &mut chain);
            }
        }
        if let Some(flight) = &self.flight {
            let bar = flight.bar(body, radius);
            body = flight.body(body);
            left_behind(bar, body, &mut chain);
            self.bar_behind = Some(bar);
        }
        self.body = body;
        let behind = self.bar_behind;
        // Where the bar's own things show: the bar left behind while the island is on its way.
        let base = behind.unwrap_or(body);
        self.chain = chain_of(&chain);
        self.splits.clone_from(&chain);
        let drip = self.drip.take().filter(|_| !away);
        if let Some(drip) = &drip {
            self.chain[2 * MAX_DROPS] = drip.shape;
        }
        self.drip_shape = drip.as_ref().map_or([0.0; 4], |drip| drip.shape);
        let merge = merge.or_else(|| {
            let blends = !chain.is_empty() || drip.is_some() || !self.glass.is_empty();
            blends.then(|| Merge {
                hang: [body[0], body[1], 0.0, 0.0],
                ..Merge::default()
            })
        });
        let corner = (radius, power);
        let fade = self.stage.morph.layers[COLLAPSED_LAYER]
            .value()
            .clamp(0.0, 1.0);
        let vanish = if self.stage.fading() { fade } else { 1.0 };
        let faded = |paint: [f32; 4]| paint.map(|channel| channel * vanish);
        if strength > 0.0 {
            let shade = faded([0.0, 0.0, 0.0, 0.35 * strength]);
            let line = faded([0.0, 0.0, 0.0, 0.3 * strength]);
            match &merge {
                Some(merge) => {
                    sprites.push(Sprite::merged_shadow(
                        body,
                        shade,
                        corner,
                        merge,
                        (15.0, 10.0),
                    ));
                    sprites.push(Sprite::merged(body, line, corner, merge, MERGED_OUTLINE));
                }
                None => {
                    sprites.push(Sprite::drop_shadow(body, shade, radius, 15.0, 10.0));
                    sprites.push(Sprite::ring(
                        [body[0] - 1.0, body[1] - 1.0, body[2] + 2.0, body[3] + 2.0],
                        line,
                        radius + 1.0,
                        power,
                    ));
                }
            }
        }
        let glass = faded(color(SURFACE).map(|channel| channel * self.look.opacity));
        let edge = faded(tinted(SURFACE1, SURFACE_BORDER_ALPHA));
        match &merge {
            Some(merge) => {
                sprites.push(Sprite::merged(body, glass, corner, merge, MERGED_FILL));
            }
            None => sprites.push(Sprite::shape(body, glass, radius, power)),
        }
        let border = self.look.border;
        if border > 0.0 {
            sprites.push(
                match &merge {
                    Some(merge) => Sprite::merged(body, edge, corner, merge, MERGED_RIM),
                    None => Sprite::ring(body, edge, radius, power),
                }
                .lined(border),
            );
        }

        self.content = sprites.len();
        self.row.clear();
        // Over a fullscreen window only what is kept there shows: no glow and no rims.
        let whole = !self.stage.hidden() && !self.stage.perching();
        if self.look.glow > 0.0 && fade > 0.001 && self.aura.is_lit() && whole {
            let reach = merge.as_ref().map_or(base[3], |merge| {
                (merge.hang[1] + merge.hang[3] - base[1]).max(base[3])
            });
            let area = [base[2], reach];
            let due = self.aura_shown.is_none_or(|(_, made, at)| {
                made.elapsed() + self.frame_time / 2 >= self.on_beat(TICK) || at != area
            });
            if due {
                if self.aura_room.is_none() {
                    self.aura_room = painter.glow_room();
                }
                let part = AuraPart {
                    field: (base[2], base[3]),
                    offset: (0.0, 0.0),
                };
                let light = self.aura.pixels_of(base[2], reach, self.look.glow, part);
                self.aura_shown = self
                    .aura_room
                    .and_then(|room| painter.glow(gpu, room, light))
                    .map(|uv| (uv, Instant::now(), area));
            }
            if let Some((uv, _, _)) = self.aura_shown {
                sprites.push(match &merge {
                    Some(merge) if behind.is_none() => {
                        Sprite::merged_glow(body, uv, fade, corner, merge)
                    }
                    _ => Sprite::soft(base, uv, [fade; 4], radius.min(base[3] / 2.0), power),
                });
            }
        }
        if fade > 0.001 && whole {
            let menu = merge.as_ref().map_or(1.0, |merge| {
                (1.0 - merge.hang[3] / RIM_MENU_FADE).clamp(0.0, 1.0)
            });
            for rim in self.rims() {
                // The menu hangs from the bottom.
                let under = if rim.edge == Edge::Bottom { menu } else { 1.0 };
                let rounding = radius.min(base[3] / 2.0);
                sprites.extend(rim::draw(&rim, base, rounding, fade * under));
            }
        }
        self.placed.clear();
        let edges = |[x, y, w, h]: [f32; 4]| [x, y, x + w, y + h];
        let panel_clip = edges(body);
        let clip = edges(base);
        if let Some(Dripped {
            shape,
            picture: Some(picture),
            side,
            opacity,
        }) = &drip
            && *side > 0.5
            && *opacity > 0.001
        {
            let from = sprites.len();
            let rect = [shape[0] - side / 2.0, shape[1] - side / 2.0, *side, *side];
            painter.picture(gpu, picture, Framing::Contain, rect, scale, &mut sprites);
            for sprite in &mut sprites[from..] {
                *sprite = sprite.faded(*opacity * fade);
            }
        }
        let mut marks: Vec<Mark> = Vec::new();
        if fade > 0.001 {
            let shown: Vec<_> = self.shown(false).collect();
            let edge = bar::edge(&self.stage.layout);
            let content = self.bar_width(false);
            let perching = self.stage.perching();
            let settled = self.bar_width(true);
            let (origin, rest_origin) = if perching {
                let at = (body[0] + ((body[2] - content) / 2.0).max(0.0)) * scale;
                let at = at.round() / scale;
                (at, at)
            } else {
                let at = ((viewport - settled) / 2.0 * scale).round() / scale;
                (at + (settled - content) / 2.0, at)
            };
            let start = origin + edge;
            let rest_row = top + (COLLAPSED_H - WIDGET_H) / 2.0;
            let row = rest_row + ((base[3] - COLLAPSED_H) / 2.0).max(0.0);
            // Where each widget is once the bar stops moving.
            let rests: Vec<f32> = self
                .shown(true)
                .scan(rest_origin + edge, |at, (_, width, _, _)| {
                    let here = *at;
                    *at += width;
                    Some(here)
                })
                .collect();
            let collapsed = self.stage.mode == Mode::Collapsed;
            let held = self.holding(false);
            self.bar_glass.begin(self.pointer);
            sprites.extend(self.set_tint(&shown, (start, row), held));
            let mut at = start;
            for ((kind, width, presence, rest), settles) in shown.iter().zip(rests) {
                let settles = if perching { at } else { settles };
                let place = |sprite: &Sprite, slide: f32| {
                    sprite.glided(
                        (settles, rest_row),
                        (at - settles + slide, row - rest_row),
                        scale,
                    )
                };
                let tint = self.hover_tint(*kind, (at, row), held);
                let Some(cached) = self.cache.get(kind) else {
                    continue;
                };
                let fold = if self.stage.perching() {
                    clip
                } else {
                    [at, row, at + width, row + WIDGET_H]
                };
                self.row.push((*kind, [at, row, *width, WIDGET_H]));
                let opacity = fade
                    * if *rest <= 0.0 && !self.stage.perching() {
                        smoothstep(*presence)
                    } else {
                        1.0
                    };
                for (index, hit) in cached.drawn.hits.iter().enumerate() {
                    if !collapsed {
                        break;
                    }
                    self.placed.push(Placed {
                        widget: *kind,
                        index,
                        x: at + hit.rect[0],
                        y: row,
                        w: hit.rect[2],
                    });
                }
                sprites.extend(tint);
                let carried: Vec<(usize, usize)> = cached
                    .drawn
                    .marks
                    .iter()
                    .filter(|mark| self.carry.hides(&mark.key, mark.home))
                    .map(|mark| mark.sprites)
                    .collect();
                marks.extend(cached.drawn.marks.iter().map(|mark| {
                    let mut mark = mark.clone().moved(at, row);
                    mark.opacity *= opacity;
                    mark
                }));
                if let Some((middle, drip)) = &cached.drawn.drip {
                    let centre = row + WIDGET_H / 2.0;
                    self.drip = Some(Dripped {
                        shape: [at + middle, centre + drip.below, drip.radius, drip.blend],
                        picture: drip.picture.clone(),
                        side: drip.side,
                        opacity: drip.opacity * opacity,
                    });
                }
                let rev = self.stage.perches.reveal(kind.0);
                let c1 = (self.stage.perching() && rev < 0.999)
                    .then_some(cached.drawn.lead)
                    .flatten();
                let slide = -(1.0 - rev) * fold::C1_SLIDE;
                let text_fade = crate::math::smooth(0.0, fold::C1_FADE_END, rev);
                let text_clip = c1.map(|(_, lead_right)| {
                    [(at + lead_right).max(clip[0]), clip[1], clip[2], clip[3]]
                });
                sprites.extend(
                    cached
                        .drawn
                        .sprites
                        .iter()
                        .enumerate()
                        .filter(|(index, _)| {
                            !carried
                                .iter()
                                .any(|(from, to)| (*from..*to).contains(index))
                        })
                        .map(|(index, sprite)| match (c1, text_clip) {
                            (Some((lead_end, _)), Some(text_clip)) if index >= lead_end => {
                                place(sprite, slide)
                                    .within(text_clip)
                                    .faded(opacity * text_fade)
                            }
                            _ => place(sprite, 0.0).within(fold).within(clip).faded(opacity),
                        }),
                );
                let turning = sprites.len();
                for morph in &cached.drawn.morphs {
                    panel::morph_sprites(morph, &mut sprites);
                }
                let morph_end = sprites.len();
                if let Some((busy, rect)) = cached.drawn.busy {
                    let shone = self
                        .bar_beams
                        .entry(*kind)
                        .or_default()
                        .shine(busy, self.shown_at);
                    if let Some((phase, strength)) = shone {
                        self.beaming = true;
                        panel::beam_sprites(
                            rect,
                            crate::ui::CONTROL_RADIUS,
                            phase,
                            strength,
                            &mut sprites,
                        );
                    }
                }
                match (c1, text_clip) {
                    (Some(_), Some(text_clip)) => {
                        for sprite in &mut sprites[turning..morph_end] {
                            *sprite = place(sprite, slide)
                                .within(text_clip)
                                .faded(opacity * text_fade);
                        }
                        for sprite in &mut sprites[morph_end..] {
                            *sprite = place(sprite, 0.0).within(fold).within(clip).faded(opacity);
                        }
                    }
                    _ => {
                        for sprite in &mut sprites[turning..] {
                            *sprite = place(sprite, 0.0).within(fold).within(clip).faded(opacity);
                        }
                    }
                }
                at += width;
            }
            self.bar_glass.finish();
        } else {
            self.bar_glass.begin(None);
            self.bar_glass.finish();
        }
        self.panel_sprites(panel_clip, &mut sprites);
        self.chrome_sprites(glyphs, painter, gpu, panel_clip, &mut sprites);
        if let Some(menu) = &self.menu {
            marks.extend(menu.marks.iter().cloned());
        }
        self.carry.aim(&marks);
        if let Some(menu) = &mut self.menu {
            menu.hidden = menu
                .icon_keys()
                .filter(|key| self.carry.hides(key, Home::Menu))
                .map(str::to_owned)
                .collect();
        }
        self.menu_sprites(painter, gpu, &mut sprites);
        self.carry
            .sprites(&marks, painter, gpu, scale, &mut sprites);
        let perching = self.stage.perching();
        self.bubble.sprites(
            &self.carried,
            scale,
            (radius.min(COLLAPSED_H / 2.0), power),
            panel_clip,
            |name| {
                if perching {
                    self.stage.perches.reveal(name)
                } else {
                    1.0
                }
            },
            &mut sprites,
        );
        self.retip();
        self.tip_sprites(painter, gpu, &mut sprites);
        sprites
    }

    /// The hover on each set of widgets side by side, which show it together.
    fn set_tint(
        &mut self,
        shown: &[(Widget, f32, f32, f32)],
        (start, row): (f32, f32),
        held: bool,
    ) -> Vec<Sprite> {
        let group = &self.stage.layout.group;
        let widths = shown
            .iter()
            .map(|(kind, width, ..)| (group.contains(kind), *width));
        let found = sets(widths, start);
        let inset = self.stage.layout.spacing / 2.0;
        let pointer = self.pointer;
        let mut lit = Vec::new();
        for (place, (x, w)) in found.into_iter().enumerate() {
            let over = pointer.is_some_and(|at| inside([x, row, w, WIDGET_H], at));
            let shape = Sprite::shape(
                [x + inset, row, w - 2.0 * inset, WIDGET_H],
                [0.0; 4],
                CONTROL_RADIUS,
                2.0,
            );
            let pane = BarPane::Set(place);
            lit.extend(self.bar_glass.lit(pane, None, shape, over, held));
        }
        lit
    }

    /// The hover on each of `kind`'s hits that shows one.
    fn hover_tint(&mut self, kind: Widget, (at, row): (f32, f32), held: bool) -> Vec<Sprite> {
        let Some(cached) = self.cache.get(&kind) else {
            return Vec::new();
        };
        let over = self.pointer.and_then(|pointer| {
            cached.drawn.hits.iter().rposition(|hit| {
                inside([at + hit.rect[0], row, hit.rect[2], hit.rect[3]], pointer)
                    && !matches!(hit.tint, Tint::None)
            })
        });
        let mut lit = Vec::new();
        for (index, hit) in cached.drawn.hits.iter().enumerate() {
            let shape = match hit.tint {
                Tint::None => continue,
                Tint::Control(inset) => Sprite::shape(
                    [
                        at + hit.rect[0] + inset,
                        row,
                        hit.rect[2] - 2.0 * inset,
                        WIDGET_H,
                    ],
                    [0.0; 4],
                    CONTROL_RADIUS,
                    2.0,
                ),
            };
            let pane = BarPane::Hit(kind, index);
            let over = over == Some(index);
            lit.extend(self.bar_glass.lit(pane, None, shape, over, held));
        }
        lit
    }

    fn tip_sprites(&self, painter: &mut Painter, gpu: &Gpu, out: &mut Vec<Sprite>) {
        let Some(tip) = &self.tip else {
            return;
        };
        if tip.since.elapsed() < TIP_DELAY || tip.text.is_empty() {
            return;
        }
        tooltip::sprites(painter, gpu, &tip.text, tip.at, self.scale, out);
    }
}
