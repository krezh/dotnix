//! The hover: a pane of lit glass under the pointer. It comes in and goes out on the island's
//! content springs, its light follows the pointer across it, and it gives under a press. Along a
//! list it slides from one thing to the next instead, its leading edge ahead of its trailing one.

use std::{collections::HashMap, hash::Hash, time::Instant};

use super::renderer::Sprite;
use crate::{
    math::color,
    spring::{Spring, SpringConfig},
    stage::{CONTENT_IN, CONTENT_OUT, SHAPE_SPRING, glide},
    theme::{ACCENT, TINT},
};

/// How far a press draws the glass in from each edge.
pub const PRESS_INSET: f32 = 2.0;
/// How big glass sliding along a list is as it comes in, as a share of what it comes in on.
const GROWN_FROM: f32 = 0.94;
/// Coming back from less than this far in, glass is lit where the pointer is rather than its
/// light gliding over from where it was.
const APPEAR: f32 = 0.05;
/// Less than this far in, glass draws nothing.
const UNSEEN: f32 = 0.0005;

struct Pane {
    shown: Spring,
    pressed: Spring,
    light: [Spring; 2],
    over: bool,
    /// Asked after in this frame.
    seen: bool,
}

impl Pane {
    fn new(light: [f32; 2]) -> Self {
        Self {
            shown: Spring::new(0.0, CONTENT_IN, 0.002),
            pressed: Spring::new(0.0, SHAPE_SPRING, 0.002),
            light: light.map(|at| Spring::new(at, SHAPE_SPRING, 0.1)),
            over: false,
            seen: true,
        }
    }

    fn springs(&mut self) -> [&mut Spring; 4] {
        let [x, y] = &mut self.light;
        [&mut self.shown, &mut self.pressed, x, y]
    }

    fn is_settled(&self) -> bool {
        self.shown.is_settled()
            && self.pressed.is_settled()
            && self.light.iter().all(Spring::is_settled)
    }

    fn is_gone(&self) -> bool {
        !self.over && self.shown.is_settled() && self.shown.value() <= UNSEEN
    }

    fn reset_light(&mut self, light: [f32; 2]) {
        self.light[0].reset(light[0]);
        self.light[1].reset(light[1]);
    }

    fn aim_light(&mut self, light: [f32; 2]) {
        self.light[0].retarget(light[0], SHAPE_SPRING);
        self.light[1].retarget(light[1], SHAPE_SPRING);
    }

    fn press(&mut self, held: bool) {
        let press = if held { 1.0 } else { 0.0 };
        if self.pressed.target() != press {
            self.pressed.retarget(press, SHAPE_SPRING);
        }
    }

    /// `shape` with its rect `rect`, left, top, right and bottom before the press draws it in, as
    /// this glass; its light is from `origin`.
    fn draw(
        &self,
        shape: Sprite,
        [left, top, right, bottom]: [f32; 4],
        origin: [f32; 2],
        tone: Tone,
    ) -> Option<Sprite> {
        let shown = self.shown.value().clamp(0.0, 1.0);
        if shown <= UNSEEN {
            return None;
        }
        let press = self.pressed.value().clamp(0.0, 1.0);
        let inset = PRESS_INSET * press;
        let mut sprite = shape;
        sprite.rect = [
            left + inset,
            top + inset,
            (right - left - 2.0 * inset).max(0.0),
            (bottom - top - 2.0 * inset).max(0.0),
        ];
        let light = [
            self.light[0].value() + origin[0] - sprite.rect[0],
            self.light[1].value() + origin[1] - sprite.rect[1],
        ];
        let (tint, chosen) = match tone {
            Tone::Pointer => (ACCENT, false),
            Tone::Chosen => (TINT, true),
        };
        let tint = color(tint).map(|channel| channel * shown);
        Some(sprite.glassed(tint, light, press, chosen))
    }
}

/// What glass shows: where the pointer is, in the accent, or what is chosen, in the gray the
/// style gives a choice.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Pointer,
    Chosen,
}

/// Glass sliding along a list. Its light is where it is on the surface.
struct Slide<K> {
    pane: Pane,
    /// Left, top, right and bottom.
    edges: [Spring; 4],
    /// How each edge moves: the leading one with the shape, the trailing one after it.
    ways: [SpringConfig; 4],
    /// What it is on or was last on.
    on: Option<K>,
    /// Where that is.
    rect: [f32; 4],
    over_now: bool,
    drawn: bool,
}

impl<K> Slide<K> {
    fn new(light: [f32; 2]) -> Self {
        Self {
            pane: Pane::new(light),
            edges: std::array::from_fn(|_| Spring::new(0.0, CONTENT_IN, 0.1)),
            ways: [CONTENT_IN; 4],
            on: None,
            rect: [0.0; 4],
            over_now: false,
            drawn: false,
        }
    }

    fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        self.pane.springs().into_iter().chain(&mut self.edges)
    }

    fn is_settled(&self) -> bool {
        self.pane.is_settled() && self.edges.iter().all(Spring::is_settled)
    }
}

/// The glass of one surface, by what each pane covers and by the list each slide moves along.
pub struct Glass<K> {
    panes: HashMap<K, Pane>,
    lists: HashMap<K, Slide<K>>,
    pointer: Option<(f32, f32)>,
}

impl<K> Default for Glass<K> {
    fn default() -> Self {
        Self {
            panes: HashMap::new(),
            lists: HashMap::new(),
            pointer: None,
        }
    }
}

fn edges_of([x, y, w, h]: [f32; 4]) -> [f32; 4] {
    [x, y, x + w, y + h]
}

impl<K: Copy + Eq + Hash> Glass<K> {
    /// Starts a frame with the pointer at `pointer`, in the space of the shapes asked about.
    pub fn begin(&mut self, pointer: Option<(f32, f32)>) {
        self.pointer = pointer;
        for pane in self.panes.values_mut() {
            pane.seen = false;
        }
        for slide in self.lists.values_mut() {
            slide.pane.seen = false;
            slide.over_now = false;
            slide.drawn = false;
        }
    }

    /// `shape`, what `key` covers, as its glass this frame: `over` while the pointer is on it and
    /// `held` while a press holds it. In a `list`, the glass slides there from wherever it is on
    /// that list. Nothing while no glass shows there.
    pub fn lit(
        &mut self,
        key: K,
        list: Option<K>,
        shape: Sprite,
        over: bool,
        held: bool,
    ) -> Option<Sprite> {
        match list {
            Some(list) => self.slid(list, key, shape, over, held),
            None => self.pane(key, shape, over, held),
        }
    }

    fn pane(&mut self, key: K, shape: Sprite, over: bool, held: bool) -> Option<Sprite> {
        let [x, y, w, h] = shape.rect;
        let light = self.pointer.map(|(px, py)| [px - x, py - y]);
        if over && !self.panes.contains_key(&key) {
            self.panes
                .insert(key, Pane::new(light.unwrap_or([w / 2.0, h / 2.0])));
        }
        let pane = self.panes.get_mut(&key)?;
        pane.seen = true;
        if over {
            if let Some(light) = light {
                if !pane.over && pane.shown.value() < APPEAR {
                    pane.reset_light(light);
                } else {
                    pane.aim_light(light);
                }
            }
            if !pane.over {
                pane.over = true;
                pane.shown.retarget(1.0, CONTENT_IN);
            }
        } else if pane.over {
            pane.over = false;
            pane.shown.retarget(0.0, CONTENT_OUT);
        }
        pane.press(over && held);
        pane.draw(shape, edges_of(shape.rect), [x, y], Tone::Pointer)
    }

    fn slid(&mut self, list: K, key: K, shape: Sprite, over: bool, held: bool) -> Option<Sprite> {
        let rect = edges_of(shape.rect);
        let middle = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
        let pointer = self.pointer.map(|(x, y)| [x, y]);
        if over && !self.lists.contains_key(&list) {
            self.lists
                .insert(list, Slide::new(pointer.unwrap_or(middle)));
        }
        let slide = self.lists.get_mut(&list)?;
        slide.pane.seen = true;
        if over {
            slide.over_now = true;
            if slide.on != Some(key) {
                let hidden = !slide.pane.over && slide.pane.shown.value() < APPEAR;
                if hidden || slide.on.is_none() {
                    for (index, edge) in slide.edges.iter_mut().enumerate() {
                        let centre = middle[index % 2];
                        edge.reset(centre + (rect[index] - centre) * GROWN_FROM);
                    }
                    slide.ways = [CONTENT_IN; 4];
                    slide.pane.reset_light(pointer.unwrap_or(middle));
                } else {
                    let now = [
                        slide.edges[0].value() + slide.edges[2].value(),
                        slide.edges[1].value() + slide.edges[3].value(),
                    ];
                    let to = [rect[0] + rect[2], rect[1] + rect[3]];
                    slide.ways = [
                        glide(to[0] < now[0]),
                        glide(to[1] < now[1]),
                        glide(to[0] > now[0]),
                        glide(to[1] > now[1]),
                    ];
                }
                slide.on = Some(key);
            } else {
                // What it is on moves whole, such as a row sliding in, and takes it along.
                let by = [rect[0] - slide.rect[0], rect[1] - slide.rect[1]];
                let kept = |edge: usize| (rect[edge] - slide.rect[edge] - by[edge % 2]).abs() < 0.5;
                if kept(2) && kept(3) {
                    for (index, edge) in slide.edges.iter_mut().enumerate() {
                        edge.shift(by[index % 2]);
                    }
                }
            }
            slide.rect = rect;
            for (index, edge) in slide.edges.iter_mut().enumerate() {
                edge.retarget(rect[index], slide.ways[index]);
            }
            if let Some(pointer) = pointer {
                slide.pane.aim_light(pointer);
            }
            if !slide.pane.over {
                slide.pane.over = true;
                slide.pane.shown.retarget(1.0, CONTENT_IN);
            }
            slide.pane.press(held);
        }
        if slide.on != Some(key) || slide.drawn {
            return None;
        }
        slide.drawn = true;
        let edges = slide.edges.each_ref().map(Spring::value);
        slide.pane.draw(shape, edges, [0.0, 0.0], Tone::Pointer)
    }

    /// `shape`, what `key` covers, as glass in `tone` that always shows: the chosen one of a list
    /// the pointer and the keys both move through, or a picked tab. Its light follows the pointer
    /// while it is on it and rests in its middle otherwise.
    pub fn glazed(&mut self, key: K, shape: Sprite, held: bool, tone: Tone) -> Sprite {
        let [x, y, w, h] = shape.rect;
        let middle = [w / 2.0, h / 2.0];
        let pane = self.panes.entry(key).or_insert_with(|| {
            let mut pane = Pane::new(middle);
            pane.shown.reset(1.0);
            pane.over = true;
            pane
        });
        pane.seen = true;
        let over = self
            .pointer
            .filter(|&(px, py)| px >= x && py >= y && px < x + w && py < y + h);
        pane.aim_light(over.map_or(middle, |(px, py)| [px - x, py - y]));
        pane.press(over.is_some() && held);
        pane.draw(shape, edges_of(shape.rect), [x, y], tone)
            .unwrap_or(shape)
    }

    /// Ends a frame: what was not asked after is no longer shown, glass whose list the pointer
    /// left goes out, and what has gone is let go of.
    pub fn finish(&mut self) {
        for slide in self.lists.values_mut() {
            if !slide.over_now {
                if slide.pane.over {
                    slide.pane.over = false;
                    slide.pane.shown.retarget(0.0, CONTENT_OUT);
                }
                slide.pane.press(false);
            }
        }
        self.panes.retain(|_, pane| pane.seen && !pane.is_gone());
        self.lists
            .retain(|_, slide| slide.pane.seen && !slide.pane.is_gone());
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        for pane in self.panes.values_mut() {
            for spring in pane.springs() {
                spring.advance(dt, now);
            }
        }
        for slide in self.lists.values_mut() {
            for spring in slide.springs() {
                spring.advance(dt, now);
            }
        }
    }

    pub fn is_settled(&self) -> bool {
        self.panes.values().all(Pane::is_settled) && self.lists.values().all(Slide::is_settled)
    }
}

#[cfg(test)]
#[path = "glass_test.rs"]
mod tests;
