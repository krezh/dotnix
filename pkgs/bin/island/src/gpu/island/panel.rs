use super::{pointer::pane_key, state::Island};
use crate::{
    components::{
        badge::{PULSE, pulsed},
        chart::Phase,
        slider::{HANDLE_W, HELD_H, HOVER_H},
    },
    glyphs::Glyphs,
    gpu::{
        chrome::Chrome,
        paint::Painter,
        panel::{self},
        renderer::{Gpu, NO_CLIP, Sprite, inside},
    },
    math::color,
    stage::{CONTENT_DRIFT, Mode, Panel, SURFACE_W},
    theme::TEXT,
    ui::INSET,
};

const HELD_DIM: f32 = 0.85;

impl Island {
    pub(super) fn panel_sprites(&mut self, clip: [f32; 4], out: &mut Vec<Sprite>) {
        let scale = self.scale;
        let collapsed = self.stage.mode == Mode::Collapsed;
        let active = self.stage.active_layer();
        let width = self.stage.morph.slide_width;
        let seconds = self
            .shown_at
            .saturating_duration_since(self.started)
            .as_secs_f32();
        let pulse_shown = pulsed((seconds / PULSE.as_secs_f32()).fract());
        for (layer, built) in &self.built {
            let layer = *layer;
            let faded = self.stage.morph.layers[layer].value().clamp(0.0, 1.0);
            let slide = &self.stage.morph.slides[layer];
            // Each of the pop-ups fades on its own and is cut to its own glass.
            let pieces = layer == Panel::Popups.layer() && !self.stage.pieces.is_empty();
            let clip = if pieces { NO_CLIP } else { clip };
            let opacity = if pieces {
                1.0
            } else if slide.is_settled() || collapsed {
                faded
            } else {
                1.0
            };
            if opacity <= 0.001 {
                continue;
            }
            let rest = (
                ((SURFACE_W - built.width) / 2.0 * scale).round() / scale,
                self.look.top,
            );
            let off = (slide.value() * width, -(1.0 - opacity) * CONTENT_DRIFT);
            let (x, y) = (rest.0 + off.0, rest.1 + off.1);
            if Some(layer) == active {
                self.panel_at = (x, y);
            }
            let first = out.len();
            let laid_above = built.above.unwrap_or(built.sprites.len());
            let kept = built.kept();
            match &built.kept {
                Some(indices) => out.extend(indices.iter().map(|&at| built.sprites[at as usize])),
                None => out.extend(built.sprites.iter().copied()),
            }
            let above = kept.range(0, laid_above).end;
            let own = &mut out[first..];
            let eases = self.eases.get(&layer);
            if let Some(springs) = eases {
                for ease in &built.eases {
                    let Some(spring) = springs.get(&ease.key) else {
                        continue;
                    };
                    if let Some(range) = kept.whole(ease.from, ease.to) {
                        panel::ease_sprites(ease, spring.value(), scale, &mut own[range]);
                    }
                }
            }
            built.scroll_sprites(&self.offsets, own);
            let local = self
                .pointer
                .filter(|_| Some(layer) == active)
                .map(|pointer| (pointer.0 - x, pointer.1 - y));
            let hovered = local.and_then(|local| built.answering(local, |hit| hit.hover.is_some()));
            if let Some((tint, sprites)) = hovered.and_then(|hit| hit.lit.as_ref()) {
                for &(from, to) in sprites.iter().filter(|(_, to)| *to <= laid_above) {
                    for sprite in &mut own[kept.range(from, to)] {
                        sprite.color = *tint;
                    }
                }
            }
            let held = Some(layer) == active && self.holding(true);
            let glass = self.panel_glass.entry(layer).or_default();
            glass.begin(local);
            let mut glassed = Vec::new();
            for hit in &built.hits {
                let Some(fill) = hit.hover.and_then(|fill| kept.at(fill)) else {
                    continue;
                };
                let over = hovered.is_some_and(|hovered| std::ptr::eq(hovered, hit));
                let row = hit.list.map(|(_, row)| row);
                let key = row.or(hit.typing).unwrap_or_else(|| pane_key(hit.raw));
                let list = hit.list.map(|(list, _)| list);
                if let Some(lit) = glass.lit(key, list, own[fill], over, held) {
                    own[fill] = lit;
                    glassed.push(fill);
                }
            }
            for &(key, at, tone) in &built.glazed {
                if let Some(at) = kept.at(at) {
                    let strength = own[at].color[3];
                    own[at] = glass.glazed(key, own[at], held, tone).faded(strength);
                }
            }
            glass.finish();
            for surface in built.surfaces.iter().filter(|surface| !surface.drops) {
                let out_now = self
                    .growing
                    .get(&surface.key)
                    .is_some_and(|growing| growing.open || growing.grown.value().abs() > 0.01);
                if let Some((from, to)) = surface.chip.filter(|_| out_now) {
                    for sprite in &mut own[kept.range(from, to)] {
                        sprite.color = [0.0; 4];
                    }
                }
            }
            for area in &built.scrolling {
                let stretch = self.stretch_of(&area.key);
                if stretch != 0.0 {
                    for sprite in &mut own[kept.range(area.from, area.to)] {
                        sprite.rect[1] += stretch;
                    }
                }
            }
            if let Some(held) = &self.pressed
                && held.panel
                && Some(layer) == active
                && held.sprites.1 <= laid_above
            {
                let range = kept.range(held.sprites.0, held.sprites.1);
                if !glassed.iter().any(|at| range.contains(at)) {
                    for sprite in &mut own[range] {
                        *sprite = sprite.faded(HELD_DIM);
                    }
                }
            }
            for reveal in built
                .reveals
                .iter()
                .filter(|reveal| reveal.to <= laid_above)
            {
                let shown = built
                    .anchors
                    .get(&reveal.group)
                    .is_some_and(|rect| local.is_some_and(|local| inside(*rect, local)));
                if !shown {
                    for sprite in &mut own[kept.range(reveal.from, reveal.to)] {
                        *sprite = sprite.faded(0.0);
                    }
                }
            }
            for &(from, to) in built.pulsing.iter().filter(|(_, to)| *to <= laid_above) {
                for sprite in &mut own[kept.range(from, to)] {
                    *sprite = sprite.faded(pulse_shown);
                }
            }
            for track in &built.sliding {
                if self.pulled == Some(track.key)
                    && let Some(range) = kept.whole(track.from, track.to)
                {
                    panel::pulled_sprites(track.rect, self.stretch.value(), &mut own[range]);
                }
            }
            for floating in &built.floating {
                for sprite in &mut own[kept.range(floating.from, floating.to)] {
                    *sprite = sprite.glided((0.0, 0.0), floating.off, scale);
                }
            }
            if let Some(risen) = self.rises.get(&layer) {
                for rise in built.rises.iter().filter(|rise| rise.to <= laid_above) {
                    let Some(spring) = risen.get(&rise.key) else {
                        continue;
                    };
                    let shown = spring.value().clamp(0.0, 1.0);
                    for sprite in &mut own[kept.range(rise.from, rise.to)] {
                        *sprite = sprite
                            .glided((0.0, 0.0), (0.0, (1.0 - shown) * CONTENT_DRIFT), scale)
                            .faded(shown);
                    }
                }
            }
            let (shown_w, shown_h) = (self.stage.morph.w.value(), self.stage.morph.h.value());
            let shown = [(built.width - shown_w) / 2.0, 0.0, shown_w, shown_h];
            panel::grow_sprites(built, shown, &mut out[first..first + above]);
            let over = out.split_off(first + above);
            for chart in &built.charts {
                let phase = chart.phase.map_or(1.0, Phase::now);
                panel::chart_sprites(chart, phase, 1.0 / scale, out);
            }
            for countdown in &built.countdowns {
                let gone = self
                    .countdowns
                    .get(&countdown.key)
                    .filter(|_| !countdown.running.is_zero())
                    .map_or(0.0, |since| {
                        since.elapsed().as_secs_f32() / countdown.running.as_secs_f32()
                    });
                panel::countdown_sprites(countdown, gone, out);
            }
            for marquee in &built.marquees {
                match marquee.hover {
                    Some(_) => {
                        let glided = self
                            .glides
                            .get(&marquee.key)
                            .map_or(0.0, |since| since.elapsed().as_secs_f32());
                        panel::marquee_sprites(marquee, glided, panel::glided(glided), out);
                    }
                    None => panel::marquee_sprites(marquee, seconds, 1.0, out),
                }
            }
            for (rect, clip) in built.carets.iter().filter(|_| built.grow.is_none()) {
                out.push(panel::caret_sprite(*rect, *clip, seconds));
            }
            for morph in built.morphs.iter().filter(|_| built.grow.is_none()) {
                panel::morph_sprites(morph, out);
            }
            // Drawn apart from the grow, which moves and fades only the sprites it holds, so while a
            // view grows they would hang where they were laid out over both pages.
            let growing = built.grow.is_some();
            for pulse in built.pulses.iter().filter(|_| !growing) {
                out.push(panel::pulse_sprite(pulse, seconds));
            }
            for beamed in built.beams.iter().filter(|_| !growing) {
                let shone = self
                    .panel_beams
                    .entry(beamed.key)
                    .or_default()
                    .shine(beamed.busy, self.shown_at);
                if let Some((phase, strength)) = shone {
                    self.beaming = true;
                    let from = out.len();
                    panel::beam_sprites(
                        beamed.rect,
                        beamed.radius,
                        phase,
                        strength * beamed.fade,
                        out,
                    );
                    if let Some(clip) = &beamed.clip {
                        for sprite in &mut out[from..] {
                            *sprite = sprite.within(*clip);
                        }
                    }
                }
            }
            for track in &built.sliding {
                let (Some(grip), Some((fill, _))) = (self.grips.get(&track.key), track.fill) else {
                    continue;
                };
                let tall = grip.value().max(0.0);
                if tall <= 0.5 {
                    continue;
                }
                let level = eases
                    .and_then(|springs| springs.get(&fill))
                    .map_or(0.0, |spring| spring.value().clamp(0.0, 1.0));
                let wide = HANDLE_W + ((tall - HOVER_H) / (HELD_H - HOVER_H)).clamp(0.0, 1.0);
                let pull = if self.pulled == Some(track.key) {
                    self.stretch.value()
                } else {
                    0.0
                };
                let x = track.rect[0] + pull.min(0.0) + (track.rect[2] + pull.abs()) * level
                    - wide / 2.0;
                let y = track.rect[1] + (track.rect[3] - tall) / 2.0;
                out.push(Sprite::shadow(
                    [x - 3.0, y - 2.0, wide + 6.0, tall + 6.0],
                    [0.0, 0.0, 0.0, 0.25],
                    wide / 2.0,
                    3.0,
                    1.0,
                ));
                out.push(Sprite::shape(
                    [x, y, wide, tall],
                    color(TEXT),
                    wide / 2.0,
                    2.0,
                ));
            }
            let inner = out.len();
            for area in &built.scrolling {
                let stretch = self.stretch_of(&area.key);
                panel::pulled_along(&mut out[first + above..inner], area.rect, stretch);
            }
            for surface in &built.surfaces {
                if let Some(growing) = self.growing.get(&surface.key) {
                    panel::surface_sprites(
                        surface,
                        &over,
                        laid_above,
                        (growing.left.value(), growing.width.value()),
                        (growing.grown.value(), growing.revealed.value()),
                        out,
                    );
                }
            }
            let mut shown = first;
            for at in first..inner {
                let sprite = out[at].glided(rest, off, scale).faded(opacity).within(clip);
                if sprite.seen() {
                    out[shown] = sprite;
                    shown += 1;
                }
            }
            out.drain(shown..inner);
            for sprite in &mut out[shown..] {
                *sprite = sprite.glided(rest, off, scale).faded(opacity);
            }
        }
    }

    pub(super) fn chrome_sprites(
        &mut self,
        glyphs: &Glyphs,
        painter: &mut Painter,
        gpu: &Gpu,
        clip: [f32; 4],
        out: &mut Vec<Sprite>,
    ) {
        let opacity = self.stage.morph.chrome.value().clamp(0.0, 1.0);
        self.chrome.clear();
        if opacity <= 0.001 {
            self.chrome_glass.begin(None);
            self.chrome_glass.finish();
            return;
        }
        let scale = self.scale;
        let x = ((SURFACE_W - self.strip.width()) / 2.0 * scale).round() / scale;
        let y = self.look.top + INSET;
        let drift = -(1.0 - opacity) * CONTENT_DRIFT;
        let goal = self.width_goal();
        let rest = ((SURFACE_W + goal) / 2.0 * scale).round() / scale;
        let right = (rest - INSET, self.body[0] + self.body[2] - rest);
        let held = self.holding(false);
        let mut chrome = Chrome {
            strip: &self.strip,
            glyphs,
            painter,
            gpu,
            scale,
            pointer: self.pointer,
            glass: &mut self.chrome_glass,
            held,
        };
        let first = out.len();
        let hits = chrome.draw(x, y, right, out);
        for sprite in &mut out[first..] {
            *sprite = sprite
                .glided((0.0, 0.0), (0.0, drift), scale)
                .within(clip)
                .faded(opacity);
        }
        self.chrome = hits;
    }
}
