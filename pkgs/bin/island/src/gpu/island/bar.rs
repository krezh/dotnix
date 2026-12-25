use std::{collections::HashMap, time::Instant};

use wayland_client::Proxy;

use super::state::{Cached, Island};
use crate::{
    bar::{self},
    components::marquee::TICK,
    config::{Side, Widget},
    features::WidgetCx,
    glyphs::Glyphs,
    gpu::{
        fold,
        paint::Painter,
        renderer::Gpu,
        widget::{Drawn, Layout},
    },
    rim::Rim,
    stage::{COLLAPSED_H, COLLAPSED_LAYER, Mode, PIECE_RADIUS, Panel, SHAPE_SPRING, WORDS},
};

impl Island {
    #[tracing::instrument(level = "trace", skip_all)]
    fn draw_widget(
        &mut self,
        kind: Widget,
        glyphs: &Glyphs,
        painter: &mut Painter,
        gpu: &Gpu,
        now: Instant,
    ) {
        let Widget(name) = kind;
        tracing::trace!(target: "island::frames", widget = name, "draw widget");
        let Some(feature) = self.stage.features.owning(name) else {
            return;
        };
        let state = self
            .stage
            .held
            .iter()
            .find(|slot| slot.key == name)
            .map_or_else(|| feature.snapshot(), |slot| slot.item.clone());
        let local = self
            .stage
            .locals
            .iter()
            .find(|(owner, _)| *owner == feature.name())
            .map(|(_, local)| &**local);
        let spacing = self.stage.layout.spacing;
        let grouped = self.stage.layout.group.contains(&kind);
        let half = bar::half(spacing);
        let mut w = WidgetCx::new(half, grouped, glyphs, local);
        let mut widget = feature.widget(name, &*state, &mut w);
        let asks = widget.as_ref().is_some_and(|widget| widget.droplet);
        // Over a fullscreen window the island stands as the droplets kept there, so they are drawn
        // as the bar's own widgets.
        let perched = asks
            && self.stage.fullscreen
            && !self.stage.clearing
            && self.stage.layout.over_fullscreen.contains(&kind);
        let moved = if perched {
            self.stage.perched.insert(name)
        } else {
            self.stage.perches.forget(name);
            self.stage.perched.remove(name)
        };
        // The first of them in the layout stands as the island; the rest split off it as droplets
        // of their own, so a change in which they are can change each one's part.
        let lead = self
            .stage
            .layout
            .widgets()
            .find(|Widget(widget)| self.stage.perched.contains(widget));
        let droplet = asks && lead != Some(kind);
        if moved {
            let others: Vec<Widget> = self
                .stage
                .layout
                .widgets()
                .filter(|other| *other != kind && self.stage.perched.contains(other.0))
                .collect();
            for other in others {
                self.cache.remove(&other);
            }
        }
        // There, it shows whole only for a while after it comes or changes, resting as its glyph.
        let mut opens = None;
        let mut closing_text = false;
        if perched && let Some(shown) = widget.as_mut() {
            let (open, next) = self.stage.perches.look(name, fold::said(shown), now);
            opens = next;
            if !open {
                if shown.rest.is_empty() && self.stage.perches.reveal(name) > 0.005 {
                    closing_text = true;
                } else {
                    fold::to_glyph(shown);
                }
            }
        }
        if moved {
            tracing::debug!(target: "island::frames", widget = name, perched, "perched changed");
        }
        let nothing = HashMap::new();
        let mut layout = Layout {
            painter,
            gpu,
            scale: self.scale,
            hover_inset: if droplet { 0.0 } else { spacing / 2.0 },
            half,
            grouped: grouped && !droplet,
            started: self.started,
            before: self.widget_texts.get(&kind).unwrap_or(&nothing),
            owner: format!("{}-{}", kind.0, self.output.id().protocol_id()),
        };
        let hover_inset = layout.hover_inset;
        let mut drawn = widget
            .map(|widget| layout.draw(&widget))
            .unwrap_or_default();
        if closing_text && let Some((_, lead_right)) = drawn.lead {
            let folded = lead_right + half;
            drawn.width = folded;
            if let Some((_, rect)) = &mut drawn.busy {
                rect[2] = (folded - 2.0 * hover_inset).max(0.0);
            }
        }
        self.widget_texts
            .insert(kind, std::mem::take(&mut drawn.texts));
        let redraw_at = w.next_redraw().map(|after| now + after);
        let redraw_at = match (redraw_at, opens) {
            (Some(at), Some(opens)) => Some(at.min(opens)),
            (at, opens) => at.or(opens),
        };
        let tick = now + self.on_beat(TICK);
        let moving = drawn.moving;
        let redraw_at = if moving {
            Some(redraw_at.map_or(tick, |at| at.min(tick)))
        } else {
            redraw_at
        };
        let changed = if droplet {
            self.carried.insert(kind, (drawn, true));
            self.cache.insert(
                kind,
                Cached {
                    drawn: Drawn::default(),
                    redraw_at,
                    moving,
                },
            );
            self.stage.droplets.insert(name)
        } else {
            if let Some((_, live)) = self.carried.get_mut(&kind) {
                *live = false;
            }
            self.cache.insert(
                kind,
                Cached {
                    drawn,
                    redraw_at,
                    moving,
                },
            );
            self.stage.droplets.remove(name)
        };
        if changed || moved {
            self.stage.sync_held();
        }
    }

    /// Draws the widgets the bar has no picture of yet.
    pub(super) fn draw_missing(
        &mut self,
        glyphs: &Glyphs,
        painter: &mut Painter,
        gpu: &Gpu,
        now: Instant,
    ) {
        let wanted: Vec<Widget> = self
            .stage
            .layout
            .widgets()
            .filter(|kind| !self.cache.contains_key(kind))
            .collect();
        for kind in wanted {
            self.draw_widget(kind, glyphs, painter, gpu, now);
        }
    }

    /// What the bar holds and how wide each widget is at its fold.
    pub(super) fn shown(&self, target: bool) -> impl Iterator<Item = (Widget, f32, f32, f32)> + '_ {
        let spacing = self.stage.layout.spacing;
        self.stage.layout.widgets.iter().filter_map(move |kind| {
            let Widget(name) = *kind;
            let kept = !self.stage.fullscreen || self.stage.perched.contains(name);
            if self.stage.droplets.contains(name) || !kept {
                return None;
            }
            let rest = self
                .stage
                .features
                .owning(name)
                .map_or(0.0, |feature| feature.rest_width(name, spacing));
            let presence = match self.stage.held.iter().find(|slot| slot.key == name) {
                Some(slot) if target => slot.presence.target(),
                Some(slot) => slot.presence.value().clamp(0.0, 1.0),
                None if rest > 0.0 => 0.0,
                None => return None,
            };
            let natural = self
                .cache
                .get(kind)
                .map_or(0.0, |cached| cached.drawn.width);
            let width = rest + (natural - rest).max(0.0) * presence;
            Some((*kind, width, presence, rest))
        })
    }

    pub(super) fn bar_width(&self, target: bool) -> f32 {
        let widgets = self
            .shown(target)
            .map(|(_, width, _, _)| width)
            .sum::<f32>();
        2.0 * bar::edge(&self.stage.layout) + widgets
    }

    /// What the feature the layout gives the rim shows along the island's edges.
    pub(super) fn rims(&self) -> Vec<Rim> {
        let shown = || {
            let Widget(name) = self.stage.layout.rim?;
            let local = self.stage.local(name)?;
            Some(self.stage.features.get(name)?.rims(local))
        };
        shown().unwrap_or_default()
    }

    #[tracing::instrument(level = "trace", skip_all)]
    pub(super) fn retarget(&mut self) {
        let shape = self.stage.desired_shape(Some(self.bar_width(true)));
        if self.stage.morph.fit(shape) {
            self.dirty = true;
        }
        let active = self.stage.active_layer();
        self.stage.morph.fade(active);
        // The droplets kept over a fullscreen window stay above the pop-ups; the bar's own things
        // make way for the first of them.
        if self.stage.in_pieces() {
            let shown = if self.stage.perching() { 1.0 } else { 0.0 };
            self.stage.morph.layers[COLLAPSED_LAYER].retarget(shown, WORDS);
        }
        match self.stage.mode {
            Mode::Open(kind) if bar::tab_index(kind).is_some() => {
                let at_once = self.stage.morph.chrome.value() < 0.05;
                self.strip.pick(kind, at_once);
                self.stage.morph.show_chrome();
            }
            _ => self.stage.morph.hide_chrome(),
        }
    }

    /// Has the droplets follow the widgets that asked for one.
    #[tracing::instrument(level = "trace", skip_all)]
    pub(super) fn sync_droplets(&mut self) {
        let edge = bar::edge(&self.stage.layout);
        let open = match self.stage.mode {
            Mode::Open(Panel::Feature(name)) => Some(name),
            _ => None,
        };
        // Over a fullscreen window only those kept there stand.
        let fullscreen = self.stage.fullscreen;
        let last = self.stage.layout.widgets().last();
        let carried: Vec<(Widget, f32, Side)> = self
            .stage
            .layout
            .widgets()
            .filter(|Widget(name)| !fullscreen || self.stage.perched.contains(name))
            .filter_map(|kind| {
                let (drawn, live) = self.carried.get(&kind)?;
                live.then(|| {
                    let width = (drawn.width + 2.0 * edge).ceil();
                    let width = if fullscreen {
                        width.max(COLLAPSED_H)
                    } else {
                        width
                    };
                    let side = if last == Some(kind) && !fullscreen {
                        Side::Right
                    } else {
                        self.look.bubble
                    };
                    (kind, width, side)
                })
            })
            .collect();
        let inside: Vec<Widget> = carried
            .iter()
            .map(|(kind, ..)| *kind)
            .filter(|Widget(name)| {
                open.is_some_and(|open| {
                    self.stage
                        .features
                        .owning(name)
                        .is_some_and(|feature| feature.name() == open)
                })
            })
            .collect();
        self.sync_flight(&carried, &inside);
        let taken = self.stage.hidden() || self.stage.stance().centered();
        let shown = (self.bar_shaped() || self.perch_shaped(), taken);
        self.bubble
            .aim(&carried, &inside, shown, self.stage.morph.sized);
    }

    /// Has the island's corners follow whether it is the first of the pop-ups.
    pub(super) fn round(&mut self) {
        let pieces = self.stage.in_pieces();
        if (self.stage.morph.h.value() - COLLAPSED_H).abs() < 1.5 {
            self.rounding.reset(if pieces { 1.0 } else { 0.0 });
        } else if !pieces && self.stage.mode != Mode::Collapsed {
            self.rounding.retarget(0.0, SHAPE_SPRING);
        } else if pieces {
            self.rounding.retarget(1.0, SHAPE_SPRING);
        }
    }

    pub(super) fn body_radius(&self) -> f32 {
        let h = self.body[3];
        let own = self.look.corner.0.min(h / 2.0);
        let bar = self.look.corner.0.min(COLLAPSED_H / 2.0);
        let grown = ((h - COLLAPSED_H) / 30.0).clamp(0.0, 1.0);
        let piece = (bar + (PIECE_RADIUS - bar) * grown).min(h / 2.0);
        own + (piece - own) * self.rounding.value().clamp(0.0, 1.0)
    }

    /// The island is the bar, shown and at rest in its shape, so droplets may join it.
    pub(super) fn bar_shaped(&self) -> bool {
        let morph = &self.stage.morph;
        self.stage.mode == Mode::Collapsed
            && !self.stage.fullscreen
            && (morph.h.value() - COLLAPSED_H).abs() < 1.5
            && (morph.w.value() - morph.w.target()).abs() < 3.0
    }

    /// Over a fullscreen window as the first droplet kept there, grown to its shape, so the rest
    /// may split off it.
    fn perch_shaped(&self) -> bool {
        let morph = &self.stage.morph;
        self.stage.perching()
            && (morph.h.value() - COLLAPSED_H).abs() < 1.5
            && (morph.w.value() - morph.w.target()).abs() < 3.0
    }
}
