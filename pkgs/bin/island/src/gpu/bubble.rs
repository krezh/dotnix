//! Widgets that split off the bar while they are active, as wgpu draws them: a chain of droplets
//! of the bar's glass, each splitting off the bar's end or the droplet before it, and melting back
//! into it when its widget stops splitting off.

use std::{collections::HashMap, time::Instant};

use super::{
    fold, panel,
    renderer::{Sprite, inside},
    widget::{Drawn, Hit},
};
use crate::{
    bar::WIDGET_H,
    config::{Side, Widget},
    math::{color, smooth},
    merge::{MAX_DROPS, Split},
    spring::{Spring, SpringConfig},
    stage::{COLLAPSED_H, CONTENT_DRIFT, SHAPE_SPRING},
};

/// Between a settled droplet and what it split off.
const GAP: f32 = 12.0;
/// How far a droplet pulls clear before the thread lets go, and how near it comes back before
/// the thread catches it again.
const SNAP: f32 = 7.0;
const CATCH: f32 = 4.0;
/// How deep the waist presses in where a droplet parts, as a share of half the bar's height.
const WAIST_MAX: f32 = 0.55;
/// Out: response 0.5 s with a little overshoot. Back in: 0.45 s, none.
const SPLIT: SpringConfig = SpringConfig::new(157.9, 20.1, 1.0);
const MERGE: SpringConfig = SpringConfig::new(195.0, 27.9, 1.0);
/// How strong the line round a droplet's edge is.
const RIM: f32 = 0.6;
/// How fast the thread takes hold and lets go: response 0.14 s.
const NECK: SpringConfig = SpringConfig::new(2014.2, 89.8, 1.0);
/// What it holds fading in and out: response 0.35 s.
const WORDS: SpringConfig = SpringConfig::new(322.3, 35.9, 1.0);
/// Closing the gap left by a droplet melting away further in: response 0.5 s, no overshoot.
const CLOSE: SpringConfig = SpringConfig::new(157.9, 25.1, 1.0);
/// Into the island as it grows into the droplet's own panel: response 0.22 s, quicker than the
/// panel grows, so it never hangs off it.
const INTO_PANEL: SpringConfig = SpringConfig::new(815.6, 57.1, 1.0);

/// One droplet in the chain.
struct Droplet {
    id: u64,
    widget: Widget,
    /// Which end of the bar it splits off.
    side: Side,
    /// How far along its way out it is: 0 wholly inside what it splits off, 1 settled.
    out: Spring,
    words: Spring,
    /// How firmly the waist and thread hold it: 1 joined, 0 let go.
    neck: Spring,
    attached: bool,
    /// Its widget stopped splitting off, and it is melting back in.
    leaving: bool,
    /// There is no room for it before the screen's edge: it stays in, or goes back in, until
    /// there is.
    waiting: bool,
    /// How far it still has to ease to where it parts, after what it split off melted away.
    offset: Spring,
    /// What it splits off: the bar, or the droplet with this id; `None` until first placed.
    parent: Option<Option<u64>>,
    /// Where it parted last frame.
    anchor: f32,
    /// While a panel is open, its own island: the edge nearest the island it keeps to, pushed out
    /// of the panel's way but never pulled in.
    held: Option<f32>,
    /// Its glass is the island's own, on its way between it and its panel.
    flown: bool,
    /// Where it stands once that glass has come back to it.
    rest: Option<[f32; 4]>,
    /// How wide it stands.
    width: Spring,
    rect: [f32; 4],
    split: Option<Split>,
    /// Where its widget was last drawn.
    carried_at: Option<(f32, f32)>,
}

impl Droplet {
    fn new(id: u64, (widget, width, side): (Widget, f32, Side), animate: bool) -> Self {
        let from = if animate { 0.0 } else { 1.0 };
        let mut out = Spring::new(from, SPLIT, 0.0005);
        out.retarget(1.0, SPLIT);
        let mut words = Spring::new(from, WORDS, 0.002);
        words.retarget(1.0, WORDS);
        Self {
            id,
            widget,
            side,
            out,
            words,
            neck: Spring::new(0.0, NECK, 0.002),
            attached: animate,
            leaving: false,
            waiting: false,
            offset: Spring::new(0.0, CLOSE, 0.01),
            parent: None,
            anchor: 0.0,
            held: None,
            flown: false,
            rest: None,
            width: Spring::new(width, SHAPE_SPRING, 0.1),
            rect: [0.0; 4],
            split: None,
            carried_at: None,
        }
    }

    fn leave(&mut self, how: SpringConfig) {
        if self.leaving {
            return;
        }
        self.leaving = true;
        self.out.retarget(0.0, how);
        self.words.retarget(0.0, WORDS);
    }

    /// Stays as far out as it goes, its glass being the island's from now on.
    fn fly(&mut self) {
        self.flown = true;
        self.leaving = false;
        self.waiting = false;
        self.attached = false;
        self.neck.reset(0.0);
        self.out.reset(1.0);
        self.words.retarget(1.0, WORDS);
    }

    fn gone(&self) -> bool {
        if self.flown {
            return self.leaving && self.words.value() < 0.002 && self.words.is_settled();
        }
        self.leaving && self.out.value() < 0.002 && self.out.is_settled()
    }

    /// Out, or on its way out, to stay.
    fn staying(&self) -> bool {
        !self.leaving && !self.waiting
    }

    /// Waits for room, sinking back in if it had begun to come out.
    fn wait(&mut self) {
        if self.waiting {
            return;
        }
        self.waiting = true;
        self.out.retarget(0.0, MERGE);
        self.words.retarget(0.0, WORDS);
    }

    /// There is room for it again: it splits off as if new.
    fn come_out(&mut self) {
        if !self.waiting {
            return;
        }
        self.waiting = false;
        if self.out.value() < 0.5 {
            self.attached = true;
            self.neck.reset(0.0);
        }
        self.out.retarget(1.0, SPLIT);
        self.words.retarget(1.0, WORDS);
    }

    fn advance(&mut self, dt: f32, now: Instant) {
        self.out.advance(dt, now);
        self.words.advance(dt, now);
        self.neck.advance(dt, now);
        self.offset.advance(dt, now);
        self.width.advance(dt, now);
    }

    fn is_settled(&self) -> bool {
        self.out.is_settled()
            && self.words.is_settled()
            && self.neck.is_settled()
            && self.offset.is_settled()
            && self.width.is_settled()
    }
}

pub struct Bubble {
    /// In the order they split off, innermost first.
    drops: Vec<Droplet>,
    next: u64,
    /// Widgets that went into the island with their panel, to split off next to it again.
    inside: Vec<Widget>,
}

impl Bubble {
    pub fn new() -> Self {
        Self {
            drops: Vec::new(),
            next: 0,
            inside: Vec::new(),
        }
    }

    /// Gives each widget `carried` that asked for a droplet, with how wide it is and which end of
    /// the bar it splits off, a droplet of
    /// its own, and melts away those whose widget no longer asks. A droplet whose widget's panel
    /// is `open` goes into the island with it. New ones only split off a `bar` that shows and
    /// has its shape; `hidden`, none stand at all.
    pub fn aim(
        &mut self,
        carried: &[(Widget, f32, Side)],
        open: &[Widget],
        (bar, hidden): (bool, bool),
        animate: bool,
    ) {
        let wanted: Vec<(Widget, f32, Side)> = if hidden { Vec::new() } else { carried.to_vec() };
        let wants = |widget: Widget| wanted.iter().any(|(other, ..)| *other == widget);
        for drop in &mut self.drops {
            if drop.leaving {
                continue;
            }
            if !wants(drop.widget) {
                drop.leave(MERGE);
            } else if open.contains(&drop.widget) {
                drop.leave(INTO_PANEL);
                self.inside.push(drop.widget);
            }
        }
        self.inside.retain(|widget| wants(*widget));
        for &(widget, width, side) in &wanted {
            let out = self
                .drops
                .iter()
                .any(|drop| !drop.leaving && drop.widget == widget);
            if out || !bar || open.contains(&widget) || self.drops.len() >= MAX_DROPS {
                continue;
            }
            self.next += 1;
            let drop = Droplet::new(self.next, (widget, width, side), animate);
            match self.inside.iter().position(|inside| *inside == widget) {
                Some(at) => {
                    self.inside.remove(at);
                    self.drops.insert(0, drop);
                }
                None => self.drops.push(drop),
            }
        }
        for drop in self.drops.iter_mut().filter(|drop| !drop.leaving) {
            if let Some((_, width, side)) =
                carried.iter().find(|(widget, ..)| *widget == drop.widget)
            {
                drop.side = *side;
                if !animate {
                    drop.width.reset(*width);
                } else if (*width - drop.width.target()).abs() >= 0.5 {
                    drop.width.retarget(*width, SHAPE_SPRING);
                }
            }
        }
    }

    /// The first droplet of one of `open` gives its glass to the island, which grows from it into
    /// the panel: its left and right edges.
    pub fn take_off(&mut self, open: &[Widget]) -> Option<(f32, f32)> {
        let drop = self.drops.iter_mut().find(|drop| {
            drop.split.is_some() && drop.staying() && !drop.flown && open.contains(&drop.widget)
        })?;
        drop.fly();
        drop.leave(INTO_PANEL);
        drop.split = None;
        self.inside.push(drop.widget);
        Some((drop.rect[0], drop.rect[0] + drop.rect[2]))
    }

    /// The droplet of `closed`, whose panel closed, takes its place at once if it stood in one,
    /// for the island to land on. Once nothing is `landing`, none waits for it.
    pub fn come_back(&mut self, landing: bool, closed: Option<(Widget, f32, Side)>) {
        if !landing {
            for drop in self
                .drops
                .iter_mut()
                .filter(|drop| drop.flown && !drop.leaving)
            {
                drop.leave(INTO_PANEL);
                self.inside.push(drop.widget);
            }
            return;
        }
        let Some((widget, width, side)) = closed.filter(|_| !self.landing()) else {
            return;
        };
        let Some(at) = self.inside.iter().position(|inside| *inside == widget) else {
            return;
        };
        let leaving = self
            .drops
            .iter()
            .position(|drop| drop.flown && drop.widget == widget);
        let mut drop = match leaving {
            Some(index) => self.drops.remove(index),
            None if self.drops.len() < MAX_DROPS => {
                self.next += 1;
                Droplet::new(self.next, (widget, width, side), true)
            }
            None => return,
        };
        self.inside.remove(at);
        drop.fly();
        self.drops.insert(0, drop);
    }

    fn flown(&self) -> Option<usize> {
        self.drops
            .iter()
            .position(|drop| drop.flown && !drop.leaving)
    }

    /// The island is on its way back to a droplet.
    pub fn landing(&self) -> bool {
        self.flown().is_some()
    }

    /// The left and right edges the droplet the island is on its way back to comes to rest at,
    /// beside the bar at rest between the edges `bar`.
    pub fn rest(&mut self, bar: (f32, f32), top: f32, scale: f32) -> Option<(f32, f32)> {
        let index = self.flown()?;
        let drop = &mut self.drops[index];
        let width = drop.width.value();
        let left = match drop.side {
            Side::Left => bar.0 - GAP - width,
            Side::Right => bar.1 + GAP,
        };
        let left = (left * scale).round() / scale;
        drop.rest = Some([left, top, width, COLLAPSED_H]);
        Some((left, left + width))
    }

    /// The island is back at the droplet, which has its own glass again.
    pub fn land(&mut self) {
        if let Some(index) = self.flown() {
            let drop = &mut self.drops[index];
            drop.flown = false;
            drop.rest = None;
        }
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        for drop in &mut self.drops {
            drop.advance(dt, now);
        }
        self.drops.retain(|drop| !drop.gone());
    }

    pub fn is_empty(&self) -> bool {
        self.drops.is_empty()
    }

    pub fn is_settled(&self) -> bool {
        self.drops.iter().all(Droplet::is_settled)
    }

    pub fn shift_view(&mut self, dx: f32, chain: &mut [Split]) {
        for split in chain {
            split.x += dx;
            split.anchor += dx;
            if let Some(cut) = &mut split.cut {
                *cut += dx;
            }
        }
        for drop in &mut self.drops {
            if let Some(split) = &mut drop.split {
                drop.rect[0] += dx;
                split.x += dx;
                split.anchor += dx;
                if let Some(cut) = &mut split.cut {
                    *cut += dx;
                }
            }
        }
    }

    /// The droplets against the island `body`, innermost first at each end, for the island to
    /// be drawn with them. `room` is how far across the screen reaches, left and right; one with
    /// no room before its edge waits. While a panel is `open` they stand as islands of their own;
    /// they only join an island `shaped` as the bar.
    pub fn chain(
        &mut self,
        body: [f32; 4],
        room: (f32, f32),
        (open, shaped): (bool, bool),
        scale: f32,
    ) -> Vec<Split> {
        let hh = COLLAPSED_H / 2.0;
        // Each placed this frame: its id, then its outer and inner edges.
        let mut placed: Vec<(u64, f32, f32)> = Vec::new();
        let mut chain = Vec::new();
        for index in 0..self.drops.len() {
            let drop = &self.drops[index];
            // It fades where it was, its glass gone with the island.
            if drop.flown && drop.leaving {
                continue;
            }
            let side = drop.side;
            let (dir, bar) = match side {
                Side::Left => (-1.0, body[0]),
                Side::Right => (1.0, body[0] + body[2]),
            };
            // One on its way back keeps melting into what it split off, while that is still
            // there; any other splits off the nearest staying droplet further in, or the bar.
            let back = !drop.staying();
            let kept = back
                && match drop.parent {
                    Some(None) => true,
                    Some(Some(id)) => placed.iter().any(|(placed, ..)| *placed == id),
                    None => false,
                };
            let parent = if kept {
                drop.parent.flatten()
            } else {
                self.drops[..index]
                    .iter()
                    .rev()
                    .find(|other| {
                        other.side == side
                            && (other.staying() || back)
                            && placed.iter().any(|(placed, ..)| *placed == other.id)
                    })
                    .map(|other| other.id)
            };
            let found = parent.and_then(|id| placed.iter().find(|(placed, ..)| *placed == id));
            let edge = found.map_or(bar, |(_, outer, _)| *outer);
            let cut = found.map(|(_, _, inner)| *inner);
            let drop = &mut self.drops[index];
            if drop.held.is_none() && drop.parent.is_some_and(|was| was != parent) {
                drop.offset.reset(dir * (drop.anchor - edge));
                drop.offset.retarget(0.0, CLOSE);
            }
            drop.parent = Some(parent);
            let width = drop.width.value();
            if width <= 0.5 {
                drop.rect = [0.0; 4];
                drop.split = None;
                continue;
            }
            let half = width / 2.0;
            // Where its edge nearest the island would stand while it keeps to itself: where it
            // is, unless what it split off now reaches past that.
            let need = edge + dir * GAP;
            let near = if dir < 0.0 {
                drop.rect[0] + drop.rect[2]
            } else {
                drop.rect[0]
            };
            let kept = drop
                .held
                .unwrap_or(if drop.rect[2] > 0.0 { near } else { need });
            let kept = if dir * (need - kept) > 0.0 {
                need
            } else {
                kept
            };
            let alone = open && drop.staying();
            if !drop.leaving {
                let reach = if alone { kept } else { need } + dir * width;
                if reach - GAP < room.0 || reach + GAP > room.1 {
                    drop.wait();
                } else {
                    drop.come_out();
                }
            }
            if drop.waiting && drop.out.value() < 0.002 {
                drop.held = None;
                drop.rect = [0.0; 4];
                drop.split = None;
                continue;
            }
            let (left, anchor, waist, thread) = if open && drop.staying() {
                drop.held = Some(kept);
                drop.attached = false;
                if drop.neck.target() != 0.0 {
                    drop.neck.retarget(0.0, NECK);
                }
                let middle = kept + dir * half;
                let left = ((middle - half) * scale).round() / scale;
                (left, kept - dir * GAP, 0.0, 0.0)
            } else {
                if let Some(kept) = drop.held.take() {
                    drop.offset.reset(dir * ((kept - dir * GAP) - edge));
                    drop.offset.retarget(0.0, CLOSE);
                }
                let anchor = edge + dir * drop.offset.value();
                let along = drop.out.value().max(0.0);
                let inside = anchor - dir * half;
                let outside = anchor + dir * (GAP + half);
                let middle = inside + (outside - inside) * along;
                let left = ((middle - half) * scale).round() / scale;
                let apart = dir * ((middle - dir * half) - anchor);
                if drop.attached && drop.staying() && apart > SNAP {
                    drop.attached = false;
                } else if !drop.attached && !drop.staying() && apart < CATCH {
                    drop.attached = true;
                }
                let neck = if drop.attached { 1.0 } else { 0.0 };
                if drop.neck.target() != neck {
                    drop.neck.retarget(neck, NECK);
                }
                // Nothing pinches or threads into the island while it is not the bar.
                let joins = if found.is_some() || shaped { 1.0 } else { 0.0 };
                let held = joins * drop.neck.value().clamp(0.0, 1.0);
                let coming = smooth(-2.0 * half, 0.0, apart);
                let parting = smooth(0.0, SNAP, apart);
                (
                    left,
                    anchor,
                    held * WAIST_MAX * hh * coming * (1.0 - parting),
                    held * (1.0 - WAIST_MAX) * hh * (1.0 - parting),
                )
            };
            drop.anchor = anchor;
            drop.rect = [left, body[1], width, COLLAPSED_H];
            let split = Split {
                x: left,
                width,
                waist,
                thread,
                anchor,
                cut,
            };
            if drop.flown {
                drop.split = None;
                drop.rect = drop.rest.unwrap_or(drop.rect);
            } else {
                drop.split = Some(split);
                chain.push(split);
            }
            let (outer, inner) = match side {
                Side::Left => (left, left + width),
                Side::Right => (left + width, left),
            };
            placed.push((drop.id, outer, inner));
        }
        chain
    }

    /// Nothing of it is drawn this frame.
    pub fn unplace(&mut self) {
        for drop in &mut self.drops {
            drop.rect = [0.0; 4];
            drop.split = None;
        }
    }

    /// Where it takes the pointer: each droplet out.
    pub fn rects(&self) -> Vec<[f32; 4]> {
        self.out_rects().collect()
    }

    fn out_rects(&self) -> impl Iterator<Item = [f32; 4]> + '_ {
        self.drops
            .iter()
            .filter(|drop| drop.split.is_some())
            .map(|drop| drop.rect)
    }

    fn under(&self, at: (f32, f32)) -> Option<&Droplet> {
        self.drops
            .iter()
            .find(|drop| drop.split.is_some() && inside(drop.rect, at))
    }

    pub fn covers(&self, at: (f32, f32)) -> bool {
        self.under(at).is_some()
    }

    /// What `answer` finds under `at` in a widget out in a droplet, as `carried` drew it, and
    /// where that stands: the innermost part with an answer, or the widget itself, which all of
    /// the droplet answers as.
    pub fn answer_at<T>(
        &self,
        carried: &HashMap<Widget, (Drawn, bool)>,
        at: (f32, f32),
        answer: impl Fn(&Hit) -> Option<T>,
    ) -> Option<(T, [f32; 4])> {
        let drop = self.under(at).filter(|drop| !drop.leaving)?;
        let (x, y) = drop.carried_at?;
        let (drawn, _) = carried.get(&drop.widget)?;
        let (whole, parts) = drawn.hits.split_first()?;
        parts
            .iter()
            .rev()
            .find_map(|hit| {
                let rect = [x + hit.rect[0], y, hit.rect[2], WIDGET_H];
                let answer = inside(rect, at).then(|| answer(hit)).flatten()?;
                Some((answer, rect))
            })
            .or_else(|| Some((answer(whole)?, drop.rect)))
    }

    /// Each droplet out: its widget, where the droplet is and where what it carries starts.
    pub fn carrying(&self) -> impl Iterator<Item = (Widget, [f32; 4], (f32, f32))> + '_ {
        self.drops
            .iter()
            .filter(|drop| drop.split.is_some() && !drop.leaving)
            .filter_map(|drop| Some((drop.widget, drop.rect, drop.carried_at?)))
    }

    /// Each droplet's widget, as `carried` drew it, where [`Self::chain`] placed the droplet in
    /// the bar's glass. What one whose glass is the island's holds shows only within the island,
    /// `glass`, as left, top, right and bottom.
    pub fn sprites(
        &mut self,
        carried: &HashMap<Widget, (Drawn, bool)>,
        scale: f32,
        (radius, power): (f32, f32),
        glass: [f32; 4],
        reveal: impl Fn(&str) -> f32,
        out: &mut Vec<Sprite>,
    ) {
        for drop in &mut self.drops {
            drop.carried_at = None;
            if drop.split.is_none() && !drop.flown {
                continue;
            }
            let Some((drawn, _)) = carried.get(&drop.widget) else {
                continue;
            };
            let [start, top, width, height] = drop.rect;
            let shown = drop.words.value().clamp(0.0, 1.0) * smooth(0.7, 0.98, drop.out.value());
            let offset = ((width - drawn.width) / 2.0).max(0.0);
            let at = (
                ((start + offset) * scale).round() / scale,
                top + height / 2.0 - WIDGET_H / 2.0,
            );
            let clip = [start, top, start + width, top + height];
            let dy = (1.0 - shown) * CONTENT_DRIFT / 2.0;
            let first = out.len();
            let rev = reveal(drop.widget.0);
            if rev < 0.999
                && let Some((lead_end, lead_right)) = drawn.lead
            {
                let slide = -(1.0 - rev) * fold::C1_SLIDE;
                let text_fade = shown * smooth(0.0, fold::C1_FADE_END, rev);
                let text_clip = [(at.0 + lead_right).max(clip[0]), clip[1], clip[2], clip[3]];
                out.extend(drawn.sprites.iter().copied());
                for morph in &drawn.morphs {
                    panel::morph_sprites(morph, out);
                }
                for (index, sprite) in out[first..].iter_mut().enumerate() {
                    if index < lead_end {
                        *sprite = sprite
                            .glided(at, (0.0, dy), scale)
                            .faded(shown)
                            .within(clip);
                    } else {
                        *sprite = sprite
                            .glided(at, (slide, dy), scale)
                            .faded(text_fade)
                            .within(text_clip);
                    }
                }
            } else {
                out.extend(drawn.sprites.iter().copied());
                for morph in &drawn.morphs {
                    panel::morph_sprites(morph, out);
                }
                for sprite in &mut out[first..] {
                    *sprite = sprite
                        .glided(at, (0.0, dy), scale)
                        .faded(shown)
                        .within(clip);
                }
            }
            if let Some((tint, strength)) = drawn.rim {
                out.push(
                    Sprite::ring(drop.rect, color(tint), radius, power)
                        .faded(RIM * strength * shown),
                );
            }
            if drop.flown {
                for sprite in &mut out[first..] {
                    *sprite = sprite.within(glass);
                }
                continue;
            }
            drop.carried_at = Some(at);
        }
    }
}

#[cfg(test)]
#[path = "bubble_test.rs"]
mod tests;
