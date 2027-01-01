//! A panel laid out into sprites once, at the origin; the island moves and fades them, so a morph
//! reuses them and only new data lays them out again. Charts and countdowns move on their own, so
//! their sprites are made each frame.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use super::{
    depth::Depth,
    renderer::{NO_CLIP, RING, SHAPE, Sprite, inside, overlap},
    widget::tinted,
};
use crate::{
    components::{
        card,
        chart::{BASELINE_ALPHA, FILL_ALPHA, LINE, Phase, Series, history_points},
        energy,
        figures::{self, Figures},
        marquee::{FADE as MARQUEE_FADE, GAP as MARQUEE_GAP, SPEED as MARQUEE_SPEED},
        motion::{MORPH, stagger},
        popover::{cover, opener_shown, rows_shown},
        search::RowScroll as Rows,
        slider::OnChange,
    },
    math::{color, mix, mixed, smoothstep},
    panel::{Grow, Handler, Point, SharedString},
    spring::SpringConfig,
    theme::{
        CARD_SHADOW_ALPHA, CARD_SHADOW_DROP, CARD_SHADOW_SIGMA, CRUST, RAISED_UNDER_ALPHA,
        SHEET_OPACITY, SHEET_SHADOW_ALPHA, SHEET_SHADOW_DROP, SHEET_SHADOW_SIGMA, SURFACE, TINT,
    },
    tooltip::Tooltip,
    ui::{CONTROL_RADIUS, PANEL_RADIUS},
};

/// How far a surface that drops from what opens it falls below it.
pub const DROP: f32 = 6.0;

pub const BODY: &str = "panel-body";

/// What a view growing out of a part of another is named by while it passes, and the one it replaces.
pub const GROW_COMING: &str = "grow-coming";
pub const GROW_LEAVING: &str = "grow-leaving";

/// What a card named `id` is found by. Each kind of part is found apart from the others, so a card
/// and a dropdown inside it may share a name.
pub fn frame_anchor(id: &str) -> SharedString {
    format!("frame:{id}").into()
}

/// What a part opening a list, such as a dropdown's chip or an actions button, is found by.
pub fn opener_anchor(id: &str) -> SharedString {
    format!("opens:{id}").into()
}

/// What stands next before a collapsed field, which it opens in place up to.
pub fn beside_anchor(id: &str) -> SharedString {
    format!("beside:{id}").into()
}

/// Whether a collapsed field at `chip` has no room to open `width` wide without covering what is
/// `beside` it. Without knowing what is, it has none.
pub fn is_cramped(chip: [f32; 4], beside: Option<[f32; 4]>, width: f32) -> bool {
    const CLEAR: f32 = 8.0;
    beside.is_none_or(|beside| chip[0] + chip[2] - width < beside[0] + beside[2] + CLEAR)
}

/// The height of a table row with a second line; a beam round anything taller is drawn as thick
/// as round it.
const BEAM_TALLEST: f32 = 46.0;
/// Through which part of the growing the view behind, zooming in with the card, fades away.
const GROW_GONE: (f32, f32) = (0.2, 0.5);
/// Through which part of the growing the card's own words, zooming in with it, hand over to what
/// the view holds.
const GROW_HANDS_OVER: (f32, f32) = (0.12, 0.4);
/// Where in its growing what it holds starts showing, and how much it takes to show fully.
const GROW_SHOWS: (f32, f32) = (0.15, 0.4);
/// From how far through its growing the card's surface dissolves into the panel.
const GROW_DISSOLVES: f32 = 0.75;
/// How quickly a view shrinking back turns into a card again.
const GROW_SOLIDIFIES: f32 = 0.12;
/// How much of the growing the card it grew out of takes to hand over to the surface growing
/// from it: soon, so the card itself is seen to grow.
const GROW_CARD: f32 = 0.1;
/// The card a view grows as, under what it holds.
pub const GROW_SHEET: &str = "grow-sheet";

/// The smallest rect holding both.
fn union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let (left, top) = (a[0].min(b[0]), a[1].min(b[1]));
    let (right, bottom) = (
        (a[0] + a[2]).max(b[0] + b[2]),
        (a[1] + a[3]).max(b[1] + b[3]),
    );
    [left, top, right - left, bottom - top]
}

/// Where the two overlap, if they do.
fn intersection(a: [f32; 4], b: [f32; 4]) -> Option<[f32; 4]> {
    let (left, top) = (a[0].max(b[0]), a[1].max(b[1]));
    let (right, bottom) = (
        (a[0] + a[2]).min(b[0] + b[2]),
        (a[1] + a[3]).min(b[1] + b[3]),
    );
    (right > left && bottom > top).then_some([left, top, right - left, bottom - top])
}

/// `sprite` moved and scaled by `by` so what was at `from`'s top left is at `to`'s.
fn carried(sprite: Sprite, from: [f32; 4], to: [f32; 4], by: f32) -> Sprite {
    let sprite = super::stand::folded(sprite.moved(-from[0], -from[1]), (0.0, 0.0), (by, by), 0.0)
        .moved(to[0], to[1]);
    if (by - 1.0).abs() < 0.0001 {
        sprite
    } else {
        sprite.gliding()
    }
}

/// A view growing out of a part of the one it replaces, or shrinking back into it, as a camera
/// moving into that part: its surface stretches from the part to the whole, the view behind grows
/// with it so the rest passes out over the edges as it fades, the part's own words grow and hand
/// over to what the view holds, which grows from the part's size to its own. It grows only as far as `shown`, the part of the panel the island shows as it changes
/// size. `own` are the panel's sprites before any lie over its edge.
pub fn grow_sprites(built: &Built, shown: [f32; 4], own: &mut [Sprite]) {
    let Some((grow, at)) = &built.grow else {
        return;
    };
    let (Some(&coming), Some(&leaving)) = (
        built.anchored.get(GROW_COMING),
        built.anchored.get(GROW_LEAVING),
    ) else {
        return;
    };
    let (Some(&coming_rect), Some(&leaving_rect), Some(&part)) = (
        built.anchors.get(GROW_COMING),
        built.anchors.get(GROW_LEAVING),
        built.anchors.get(&frame_anchor(&grow.anchor)),
    ) else {
        return;
    };
    let whole = union(coming_rect, leaving_rect);
    let len = own.len();
    let within = |range: (usize, usize)| range.0.min(len)..range.1.min(len);
    // The panel's body is as tall as the coming view alone, the leaving one lying over it, so
    // what it cuts off would show the two only where they overlap: they take the whole instead.
    if let Some(body) = built.scrolling.iter().find(|area| area.key == BODY) {
        let (top, bottom) = (body.rect[1], body.rect[1] + body.rect[3]);
        let at_body = |a: f32, b: f32| (a - top).abs() < 0.5 && (b - bottom).abs() < 0.5;
        let room = [whole[0], whole[1], whole[0] + whole[2], whole[1] + whole[3]];
        for range in [coming, leaving] {
            for sprite in &mut own[within(range)] {
                if at_body(sprite.clip[1], sprite.clip[3]) {
                    sprite.clip = room;
                }
                if at_body(sprite.edges[0], sprite.edges[2]) {
                    sprite.edges = super::renderer::NO_EDGES;
                }
            }
        }
    }
    let at = at.clamp(0.0, 1.0);
    let (grower, behind, open) = if grow.back {
        (leaving, coming, 1.0 - at)
    } else {
        (coming, leaving, at)
    };
    let inset = whole[0].min(whole[1]).max(0.0);
    let room = [
        shown[0] + inset,
        shown[1] + whole[1],
        shown[2] - 2.0 * inset,
        shown[3] - whole[1] - inset,
    ];
    let target = intersection(whole, room).unwrap_or(whole);
    // Under a page's tabs, which stay, nothing passes out over them.
    let top = if whole[1] > inset + 0.5 {
        shown[1] + whole[1]
    } else {
        shown[1]
    };
    let room_clip = [shown[0], top, shown[0] + shown[2], shown[1] + shown[3]];
    let full = (target[2] / part[2].max(1.0)).max(1.0);
    let even = if full > 1.001 {
        (full.powf(open) - 1.0) / (full - 1.0)
    } else {
        open
    };
    let shape = mixed(part, target, even);
    let (centre_x, centre_y) = (shape[0] + shape[2] / 2.0, shape[1] + shape[3] / 2.0);
    let through = |(from, length): (f32, f32)| smoothstep((even - from) / length);
    // As a camera moving into the card: the view behind grows with it about its middle, as far
    // as the card has grown across, so what lay around it passes out over the edges.
    let zoom = (shape[2] / part[2].max(1.0)).max(1.0);
    let camera = [
        centre_x - part[2] * zoom / 2.0,
        centre_y - part[3] * zoom / 2.0,
        part[2] * zoom,
        part[3] * zoom,
    ];
    let gone = 1.0 - through(GROW_GONE);
    for sprite in &mut own[within(behind)] {
        *sprite = carried(*sprite, part, camera, zoom)
            .within(room_clip)
            .faded(gone);
    }
    let near_card = smoothstep(open / GROW_CARD);
    if let Some(&card) = built.anchored.get(&frame_anchor(&grow.anchor)) {
        let handed = 1.0 - through(GROW_HANDS_OVER);
        for sprite in &mut own[within(card)] {
            *sprite = sprite.faded((handed / gone.max(0.001)).min(1.0));
        }
    }
    let scale = (shape[2] / target[2].max(1.0)).clamp(0.01, 1.0);
    let shows = through(GROW_SHOWS);
    let grower = within(grower);
    let layers = built
        .anchored
        .get(GROW_SHEET)
        .map_or(grower.start..grower.start, |sheet| within(*sheet));
    let solid = near_card
        * if grow.back {
            smoothstep((1.0 - open) / GROW_SOLIDIFIES)
        } else {
            1.0 - smoothstep((open - GROW_DISSOLVES) / (1.0 - GROW_DISSOLVES))
        };
    for sprite in &mut own[layers.clone()] {
        *sprite = sprite.reshaped(shape).faded(solid);
    }
    let clip = [shape[0], shape[1], shape[0] + shape[2], shape[1] + shape[3]];
    let held = [
        centre_x - whole[2] * scale / 2.0,
        centre_y - whole[3] * scale / 2.0,
        whole[2] * scale,
        whole[3] * scale,
    ];
    for sprite in &mut own[layers.end.max(grower.start)..grower.end] {
        *sprite = carried(*sprite, whole, held, scale)
            .within(clip)
            .faded(shows);
    }
}

/// Whether what `rise` holds was already there before the growing, so it does not come in again: it
/// is in the view left behind, or in the one gone back to.
pub fn stays(built: &Built, rise: &Rise) -> bool {
    built.grow.as_ref().is_some_and(|(grow, _)| {
        grow.back
            || built
                .anchored
                .get(GROW_LEAVING)
                .is_some_and(|&(from, to)| from <= rise.from && rise.to <= to)
    })
}

/// Takes down by `stretch` those of `sprites` in `rect`, a scrolling area pulled past its end.
pub fn pulled_along(sprites: &mut [Sprite], rect: [f32; 4], stretch: f32) {
    for sprite in sprites {
        let [x, y, w, h] = sprite.rect;
        if inside(rect, (x + w / 2.0, y + h / 2.0)) {
            sprite.rect[1] += stretch;
        }
    }
}

/// A history to plot.
pub struct Chart {
    pub rect: [f32; 4],
    pub series: Vec<Series>,
    pub phase: Option<Phase>,
    pub clip: Option<[f32; 4]>,
    pub fade: f32,
}

/// Something answering the pointer, innermost last.
#[derive(Default)]
pub struct Hit {
    pub rect: [f32; 4],
    /// The sprite under what it holds that shows the pointer is on it.
    pub hover: Option<usize>,
    /// The node of a field to type in, whose hover stays with it as what is typed resizes it.
    pub typing: Option<u64>,
    pub on_click: Option<Handler>,
    pub on_right: Option<Handler>,
    pub on_hover: Option<Handler>,
    pub on_point: Option<Point>,
    pub on_rows: Option<Rows>,
    pub tip: Option<Tooltip>,
    /// Acts as the button goes down rather than when it comes back up.
    pub immediate: bool,
    /// Nothing under it shows a hover or a tip.
    pub blocks: bool,
    /// Where it was laid out, cut off only by what scrolls with it.
    pub raw: [f32; 4],
    /// What it scrolls in.
    pub area: Option<usize>,
    /// The sprites it dims while held.
    pub from: usize,
    pub to: usize,
    /// What its words turn to under the pointer, and which sprites they are.
    pub lit: Option<([f32; 4], Vec<(usize, usize)>)>,
    /// The list its hover slides along, by the node holding it, and its own node there, which it
    /// keeps as it moves.
    pub list: Option<(u64, u64)>,
}

/// Sprites that show only while the pointer is in `group`'s rect.
pub struct Reveal {
    pub group: SharedString,
    pub from: usize,
    pub to: usize,
}

/// Text too wide for its slot, gliding in a loop and dissolving into both edges.
pub struct Marquee {
    pub key: u64,
    /// Glides only while the pointer is on this, otherwise resting at its start.
    pub hover: Option<[f32; 4]>,
    pub rect: [f32; 4],
    pub width: f32,
    /// At the start of the slot.
    pub sprites: Vec<Sprite>,
    pub clip: Option<[f32; 4]>,
    pub fade: f32,
}

#[derive(Clone, Copy)]
pub enum PulseKind {
    /// Breathing in and out, as something thinking.
    Glow,
    /// The nth of a row of dots waiting.
    Dot(usize),
    /// A piece this share of its track long, gliding to one end and back, as something under way
    /// that cannot say how far it has come.
    Slide(f32),
}

/// One way along the track, for [`PulseKind::Slide`].
const SLIDE_WAY: f32 = 1.8;

/// A shape whose strength, or place, follows the clock.
pub struct Pulse {
    pub rect: [f32; 4],
    pub tint: [f32; 4],
    pub radius: f32,
    pub kind: PulseKind,
    pub clip: Option<[f32; 4]>,
    pub fade: f32,
}

pub fn pulse_sprite(pulse: &Pulse, seconds: f32) -> Sprite {
    const GLOW_ALPHA: f32 = 0.55;
    if let PulseKind::Slide(share) = pulse.kind {
        let [x, y, w, h] = pulse.rect;
        let there = 1.0 - (2.0 * (seconds / (2.0 * SLIDE_WAY)).fract() - 1.0).abs();
        let eased = 0.5 - 0.5 * (there * std::f32::consts::PI).cos();
        let long = w * share.clamp(0.0, 1.0);
        return Sprite::shape(
            [x + (w - long) * eased, y, long, h],
            pulse.tint,
            pulse.radius,
            2.0,
        )
        .faded(pulse.fade)
        .within_any(pulse.clip);
    }
    let strength = match pulse.kind {
        PulseKind::Slide(_) => 1.0,
        PulseKind::Glow => {
            let t = (seconds / 1.6).fract();
            (0.5 - 0.5 * (t * std::f32::consts::TAU).cos()) * GLOW_ALPHA
        }
        PulseKind::Dot(index) => {
            let t = (seconds / 1.1).fract();
            let phase = (t - index as f32 * 0.14).rem_euclid(1.0);
            0.35 + 0.65 * (phase * std::f32::consts::TAU).sin().max(0.0)
        }
    };
    let sprite =
        Sprite::shape(pulse.rect, pulse.tint, pulse.radius, 2.0).faded(strength * pulse.fade);
    sprite.within_any(pulse.clip)
}

/// One character turning into another, or appearing or going.
pub struct Slot {
    pub from: Vec<Sprite>,
    pub from_w: f32,
    pub to: Vec<Sprite>,
    pub to_w: f32,
}

/// What two texts share stays and the rest turns in place, one character after another. Laid out
/// once, at the left of the text.
pub struct Fading {
    pub since: Instant,
    pub start: (Vec<Sprite>, f32),
    pub slots: Vec<Slot>,
    pub end: Vec<Sprite>,
}

/// A text at rest, by its characters: what draws each, and how far along each starts.
pub struct Laid {
    pub text: SharedString,
    pub sprites: Vec<Vec<Sprite>>,
    pub starts: Vec<f32>,
}

impl Laid {
    fn start(&self, at: usize) -> f32 {
        self.starts[at.min(self.starts.len() - 1)]
    }
}

pub struct Turning {
    pub figures: Figures,
    /// Each text it turns between, where it rests.
    pub laid: Vec<Laid>,
    /// The size of its words.
    pub size: f32,
    pub scale: f32,
}

pub enum Change {
    Fading(Fading),
    Turning(Turning),
}

/// Text turning into its new value.
pub struct MorphText {
    pub rect: [f32; 4],
    /// Where in `rect` it sits as its width changes: 0 at the start, 1 at the end.
    pub align: f32,
    pub change: Change,
    /// As it is once done, in place.
    pub rest: Vec<Sprite>,
    pub clip: Option<[f32; 4]>,
    pub fade: f32,
}

impl MorphText {
    pub fn is_running(&self) -> bool {
        match &self.change {
            Change::Fading(fading) => fading.since.elapsed() < MORPH,
            Change::Turning(turning) => turning.figures.turning(Instant::now()),
        }
    }
}

/// What a text is on its way from.
#[derive(Clone)]
pub enum Before {
    Words(SharedString, Instant),
    Figures(Figures),
}

impl Before {
    fn running(&self, now: Instant) -> bool {
        match self {
            Self::Words(_, since) => now.duration_since(*since) < MORPH,
            Self::Figures(figures) => figures.turning(now),
        }
    }
}

/// What was last shown at a place in a panel, for morphing from.
pub struct Shown {
    pub text: SharedString,
    pub from: Option<Before>,
    pub changed: Option<Instant>,
}

/// What a place shows now that it shows `text`, having shown `prior`. A change while the last is
/// still morphing shows at once, so text changing all the time keeps up; figures carry on instead.
pub fn noted(prior: Option<&Shown>, text: &SharedString) -> Shown {
    let now = Instant::now();
    let running = |since: &Instant| now.duration_since(*since) < MORPH;
    let (from, changed) = match prior {
        Some(prior) if prior.text != *text && figures::turns(&prior.text, text) => {
            let mut turned = match &prior.from {
                Some(Before::Figures(figures)) => figures.clone(),
                _ => Figures::new(prior.text.clone()),
            };
            turned.turn(text, figures::rises(&prior.text, text), now);
            (Some(Before::Figures(turned)), Some(now))
        }
        Some(prior) if prior.text != *text => {
            let busy = prior.changed.as_ref().is_some_and(running);
            (
                (!busy).then(|| Before::Words(prior.text.clone(), now)),
                Some(now),
            )
        }
        Some(prior) => (
            prior.from.clone().filter(|from| from.running(now)),
            prior.changed,
        ),
        None => (None, None),
    };
    Shown {
        text: text.clone(),
        from,
        changed,
    }
}

/// Figures on their way, `now`.
pub fn turning_sprites(turning: &Turning, now: Instant, out: &mut Vec<Sprite>) {
    let laid = |text: &str| turning.laid.iter().find(|laid| laid.text == text);
    let places = turning.figures.places(now, |text, at| {
        laid(text).map_or(0.0, |laid| laid.start(at))
    });
    for piece in turning.figures.pieces(now) {
        let Some(laid) = laid(&piece.text) else {
            continue;
        };
        let off = (
            places[piece.cell] - laid.start(piece.at),
            piece.off * turning.size,
        );
        out.extend(
            laid.sprites
                .get(piece.at)
                .into_iter()
                .flatten()
                .map(|sprite| {
                    sprite
                        .glided((0.0, 0.0), off, turning.scale)
                        .faded(piece.strength)
                }),
        );
    }
}

pub fn morph_sprites(morph: &MorphText, out: &mut Vec<Sprite>) {
    let shown = |sprite: &Sprite, x: f32, fade: f32| {
        sprite
            .moved(x, 0.0)
            .faded(fade * morph.fade)
            .within_any(morph.clip)
    };
    if !morph.is_running() {
        out.extend(morph.rest.iter().map(|sprite| shown(sprite, 0.0, 1.0)));
        return;
    }
    let fading = match &morph.change {
        Change::Fading(fading) => fading,
        Change::Turning(turning) => {
            let first = out.len();
            turning_sprites(turning, Instant::now(), out);
            for sprite in &mut out[first..] {
                *sprite = shown(sprite, 0.0, 1.0);
            }
            return;
        }
    };
    let progress = fading.since.elapsed().as_secs_f32() / MORPH.as_secs_f32();
    let count = fading.slots.len();
    let turned: Vec<f32> = (0..count)
        .map(|index| smoothstep(stagger(progress, index, count)))
        .collect();
    let width = |slot: &Slot, turned: f32| slot.from_w + (slot.to_w - slot.from_w) * turned;
    let end_w = fading.end.last().map_or(0.0, |last| {
        last.rect[0] + last.rect[2] - fading.end.first().map_or(0.0, |first| first.rect[0])
    });
    let total = fading.start.1
        + fading
            .slots
            .iter()
            .zip(&turned)
            .map(|(slot, turned)| width(slot, *turned))
            .sum::<f32>()
        + end_w;
    let [x, y, room, h] = morph.rect;
    let left = (x + morph.align * (room - total)).round();
    out.extend(fading.start.0.iter().map(|sprite| shown(sprite, left, 1.0)));
    let mut at = left + fading.start.1;
    for (slot, turned) in fading.slots.iter().zip(&turned) {
        let wide = width(slot, *turned);
        let cell = [at, y, at + wide, y + h];
        let place = at.round();
        out.extend(
            slot.from
                .iter()
                .map(|sprite| shown(sprite, place, 1.0 - turned).within(cell)),
        );
        out.extend(
            slot.to
                .iter()
                .map(|sprite| shown(sprite, place, *turned).within(cell)),
        );
        at += wide;
    }
    out.extend(
        fading
            .end
            .iter()
            .map(|sprite| shown(sprite, at.round(), 1.0)),
    );
}

/// What runs a beam round it.
pub struct Beamed {
    pub key: u64,
    pub busy: bool,
    pub rect: [f32; 4],
    pub radius: f32,
    /// What it is seen through.
    pub clip: Option<[f32; 4]>,
    /// The opacity of what it is in.
    pub fade: f32,
}

/// A border that moves while something is busy, kept across frames.
#[derive(Default)]
pub struct Beam {
    since: Option<Instant>,
    fading: Option<Instant>,
}

impl Beam {
    /// Where it has got to and how strong it is, if it shows.
    pub fn shine(&mut self, busy: bool, now: Instant) -> Option<(f32, f32)> {
        if busy {
            self.fading = None;
            self.since.get_or_insert(now);
        } else if self.since.is_some() {
            self.fading.get_or_insert(now);
        }
        let since = self.since?;
        let fade = self.fading.map_or(0.0, |fading| {
            now.saturating_duration_since(fading).as_secs_f32() / energy::FADE.as_secs_f32()
        });
        if fade >= 1.0 {
            *self = Self::default();
            return None;
        }
        let phase = energy::START
            + now.saturating_duration_since(since).as_secs_f32() / energy::LAP.as_secs_f32();
        Some((phase, 1.0 - smoothstep(fade)))
    }
}

/// Round the inside of `rect`, with corners of `radius`; past [`BEAM_TALLEST`] it grows no
/// thicker.
pub fn beam_sprites(rect: [f32; 4], radius: f32, phase: f32, opacity: f32, out: &mut Vec<Sprite>) {
    let scale = (rect[3].min(BEAM_TALLEST) - 2.0) / energy::UNIT_H;
    edge_beam(rect, radius, scale, (phase, opacity), energy::ENERGY, out);
}

/// Round the inside of `rect` with corners of `radius`, `scale` thick, in `hue`.
pub fn edge_beam(
    rect: [f32; 4],
    radius: f32,
    scale: f32,
    (phase, opacity): (f32, f32),
    hue: energy::Hue,
    out: &mut Vec<Sprite>,
) {
    let (width, height) = (rect[2] - 2.0, rect[3] - 2.0);
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let edge = energy::Edge {
        x: rect[0] + 1.0,
        y: rect[1] + 1.0,
        width,
        height,
        radius: (radius - 1.0).max(0.0).min(width.min(height) / 2.0),
        scale,
    };
    for dot in energy::dots(&edge, phase, opacity, hue) {
        let (x, y) = dot.at;
        let side = dot.diameter;
        out.push(Sprite::shape(
            [x - side / 2.0, y - side / 2.0, side, side],
            color(dot.color).map(|channel| channel * dot.alpha.clamp(0.0, 1.0)),
            side / 2.0,
            2.0,
        ));
    }
}

/// Sprites coming into view or going, as one.
pub struct Rise {
    pub key: u64,
    pub from: usize,
    pub to: usize,
    /// How long coming into view waits before it starts.
    pub delay: Duration,
}

/// How what opens a surface moves with it as it grows, rather than giving way at once.
#[derive(Clone, Copy)]
pub struct Glide {
    /// How far across it comes.
    pub by: f32,
    /// It shows on the grown surface as well; otherwise it gives way to the rows.
    pub stays: bool,
    /// Its color at rest.
    pub tint: [f32; 4],
    /// How far in from the surface's edges the field on it is, which grows with it.
    pub inset: f32,
    /// How far into the field its glyph reaches, which what the field holds only shows after.
    pub lead: f32,
}

/// `sprite` of a field that is to reach `wide` from `left`, now reaching from `now`: what is as wide
/// as the field is drawn from there, and the rest of what it holds is uncovered from `lead` past it.
fn fielded(
    mut sprite: Sprite,
    (left, wide): (f32, f32),
    (now, lead): (f32, f32),
    bounds: [f32; 4],
) -> Sprite {
    let by = now - left;
    if sprite.rect[2] >= wide - 1.0 {
        sprite.rect[0] += by;
        sprite.rect[2] = (sprite.rect[2] - by).max(0.0);
        sprite
    } else {
        sprite.within([now + lead, bounds[1], bounds[2], bounds[3]])
    }
}

/// A list growing out of what opens it, with what it needs to morph from that to itself.
pub struct Surface {
    pub key: SharedString,
    pub open: bool,
    /// Under what opens it, keeping their right edges together; otherwise from it, both ways.
    pub drops: bool,
    pub anchor: [f32; 4],
    /// The list, as laid out.
    pub rect: [f32; 4],
    /// What opens it rests on a fill and border, or with none, on raised glass.
    pub rest: Option<([f32; 4], [f32; 4])>,
    pub rest_radius: f32,
    /// What opens it stands off the panel like this at rest, fading as the list grows.
    pub rest_depth: Option<Depth>,
    /// Its corners once grown.
    pub radius: f32,
    pub glide: Option<Glide>,
    pub rows: (usize, usize),
    pub label: (usize, usize),
    /// What opens it, which gives way to it while it is out.
    pub chip: Option<(usize, usize)>,
    /// Its rows' hits, which wait for the rows to show.
    pub hits: (usize, usize),
    /// Its rows show, so they take the pointer.
    pub live: bool,
}

/// `grown` is 0 at what opens it and 1 at the list, and may pass them; `revealed` is how far its
/// rows have come. `sprites` starts at sprite `above` of the panel.
pub fn surface_sprites(
    surface: &Surface,
    sprites: &[Sprite],
    above: usize,
    (ax, aw): (f32, f32),
    (grown, revealed): (f32, f32),
    out: &mut Vec<Sprite>,
) {
    let look = grown.clamp(0.0, 1.0);
    if !surface.open && grown.abs() <= 0.01 {
        return;
    }
    let [home_x, ay, home_w, ah] = surface.anchor;
    let along = (ax + aw / 2.0) - (home_x + home_w / 2.0);
    let [open_x, open_y, open_w, open_h] = surface.rect;
    let w = mix(aw, open_w, grown).max(0.0);
    let h = mix(ah, open_h, grown).max(0.0).round();
    let shown_cover = cover(look);
    let (left, right, top, radius) = if surface.drops {
        let right = ax + aw;
        (
            (right - w).round(),
            right,
            (ay + mix(0.0, ah + DROP, look)).round(),
            CONTROL_RADIUS,
        )
    } else {
        let middle = ax + aw / 2.0;
        let pushed = open_x - (middle - along - open_w / 2.0);
        (
            (middle - w / 2.0 + pushed * look).round(),
            (middle + w / 2.0 + pushed * look).round(),
            mix(ay, open_y, look).round(),
            mix(surface.rest_radius, surface.radius, look),
        )
    };
    let rect = [left, top, right - left, h];
    let bounds = [left, top, right, top + h];
    let faded = |fill: [f32; 4], by: f32| fill.map(|channel| channel * by);
    out.push(Sprite::drop_shadow(
        rect,
        faded(tinted(CRUST, CARD_SHADOW_ALPHA), shown_cover),
        radius,
        CARD_SHADOW_SIGMA,
        CARD_SHADOW_DROP,
    ));
    out.push(Sprite::drop_shadow(
        rect,
        faded(tinted(CRUST, SHEET_SHADOW_ALPHA), shown_cover),
        radius,
        SHEET_SHADOW_SIGMA,
        SHEET_SHADOW_DROP,
    ));
    let under = color(SURFACE).map(|channel| channel * SHEET_OPACITY * shown_cover);
    out.push(Sprite::shape(rect, under, radius, 2.0));
    let rest = surface.rest.filter(|_| !surface.drops);
    let resting = 1.0 - shown_cover;
    let rest_depth = surface
        .rest_depth
        .filter(|_| rest.is_some() && resting > 0.0);
    if let Some(depth) = rest_depth {
        out.extend(
            depth
                .under(rect, radius)
                .into_iter()
                .map(|sprite| sprite.faded(resting)),
        );
    }
    if let Some((fill, border)) = rest {
        out.push(Sprite::shape(
            rect,
            faded(fill, 1.0 - shown_cover),
            radius,
            2.0,
        ));
        if let Some(depth) = rest_depth {
            out.extend(
                depth
                    .over(rect, radius)
                    .into_iter()
                    .map(|sprite| sprite.faded(resting)),
            );
        }
        out.push(Sprite::ring(
            rect,
            faded(border, 1.0 - shown_cover),
            radius,
            2.0,
        ));
    }
    let raised_from = !surface.drops && rest.is_none();
    let glass = if raised_from { 1.0 } else { shown_cover };
    if raised_from {
        out.push(Sprite::shape(
            rect,
            faded(tinted(CRUST, RAISED_UNDER_ALPHA), resting),
            radius,
            2.0,
        ));
    }
    out.push(
        Sprite::shape(rect, [0.0; 4], radius, 2.0)
            .carded(faded(color(TINT), glass), true)
            .grown(look),
    );
    let rows = rows_shown(look).min(revealed.clamp(0.0, 1.0));
    let opener = match surface.glide {
        Some(glide) if glide.stays => 1.0,
        Some(_) => 1.0 - rows,
        None => opener_shown(look),
    };
    if rows > 0.0 {
        let down = if surface.drops { top - open_y } else { 0.0 };
        out.extend(
            sprites[surface.rows.0 - above..surface.rows.1 - above]
                .iter()
                .map(|sprite| {
                    let sprite = sprite.moved(along, down).faded(rows);
                    match surface.glide {
                        Some(glide) => {
                            let field = (open_x + along + glide.inset, open_w - 2.0 * glide.inset);
                            fielded(
                                sprite,
                                field,
                                (left + glide.inset * look, glide.lead),
                                bounds,
                            )
                        }
                        None => sprite.within(bounds),
                    }
                }),
        );
    }
    if opener > 0.0 {
        out.extend(
            sprites[surface.label.0 - above..surface.label.1 - above]
                .iter()
                .map(|sprite| {
                    let mut sprite = sprite.moved(along, 0.0);
                    if let Some(glide) = surface.glide {
                        sprite = sprite.moved(glide.by * grown, 0.0);
                        sprite.color =
                            std::array::from_fn(|at| mix(glide.tint[at], sprite.color[at], look));
                    }
                    sprite.faded(opener)
                }),
        );
    }
}

/// How a value easing shows on the sprites it was laid out with, which are at its target.
#[derive(Clone, Copy)]
pub enum Easing {
    /// The first sprite is this share of what holds it; the rest are cut off at its end.
    Wide { whole: f32 },
    /// Moved by this much for each unit it is off.
    Shift { x: f32, y: f32 },
    /// Moved across as a share of what holds it; becomes a [`Easing::Shift`] when painted.
    Along,
    /// Gliding across as what comes before it in the same row changes width; becomes a
    /// [`Easing::Shift`] when painted.
    Beside,
    /// Faded to this strength.
    Strength,
    /// Turned this far, for pictures.
    Turn,
    /// Pictures dip to `dip` of their size halfway from 0 to 1.
    Pop { dip: f32 },
    /// Widened from `left` in step with this value.
    Stretch { left: f32 },
    /// The first sprite is an arc ending here.
    Arc,
    /// Its left or right edge is here, gliding: the edge that leads runs ahead of the one that
    /// trails, so what moves stretches toward where it is going and settles there.
    Edge { right: bool },
    /// As an edge, its top or bottom: where it comes out in what holds it, worked out when painted,
    /// so it glides down a list as another of its rows is picked.
    Down { bottom: bool },
}

/// A value that eases to its target, and the sprites showing it.
pub struct Ease {
    pub key: u64,
    pub from: usize,
    pub to: usize,
    pub easing: Easing,
    pub value: f32,
    pub config: SpringConfig,
    /// Follows the pointer outright while this track is held.
    pub follows: Option<[f32; 4]>,
}

/// `reach` is as far as it stretches from: what cuts it off past there stays.
fn stretched(sprite: &mut Sprite, left: f32, reach: f32, moved: f32, scale: f32) {
    let across = |x: f32| left + moved + (x - left) * scale;
    let shaped = sprite.params[1] == SHAPE || sprite.params[1] == RING;
    if shaped {
        sprite.rect[2] *= scale;
    }
    sprite.rect[0] = across(sprite.rect[0]);
    if sprite.clip != NO_CLIP {
        for edge in [0, 2] {
            if (left..=left + reach + 0.5).contains(&sprite.clip[edge]) {
                sprite.clip[edge] = across(sprite.clip[edge]);
            }
        }
    }
}

/// Shows `value` of `ease` on the sprites it covers.
pub fn ease_sprites(ease: &Ease, value: f32, scale: f32, sprites: &mut [Sprite]) {
    let Some(first) = sprites.first().copied() else {
        return;
    };
    let off = value - ease.value;
    match ease.easing {
        Easing::Wide { whole } => {
            let width = whole * value.clamp(0.0, 1.0);
            sprites[0].rect[2] = width;
            for sprite in sprites.iter_mut() {
                if sprite.clip != NO_CLIP {
                    sprite.clip[2] = first.rect[0] + width;
                }
            }
        }
        Easing::Shift { x, y } => {
            for sprite in sprites {
                *sprite = sprite.glided((0.0, 0.0), (off * x, off * y), scale);
            }
        }
        Easing::Along | Easing::Beside => {}
        Easing::Strength => {
            for sprite in sprites {
                *sprite = sprite.faded(value.clamp(0.0, 1.0));
            }
        }
        Easing::Turn => {
            for sprite in sprites.iter_mut().filter(|sprite| sprite.is_image()) {
                sprite.params[3] = value;
            }
        }
        Easing::Pop { dip } => {
            let lit = value.clamp(0.0, 1.0);
            let size = 1.0 - (1.0 - dip) * 4.0 * lit * (1.0 - lit);
            for sprite in sprites.iter_mut().filter(|sprite| sprite.is_image()) {
                let [x, y, w, h] = sprite.rect;
                sprite.rect = [
                    x + w * (1.0 - size) / 2.0,
                    y + h * (1.0 - size) / 2.0,
                    w * size,
                    h * size,
                ];
            }
        }
        Easing::Stretch { left } => {
            if ease.value > 0.0 {
                let scale = value / ease.value;
                for sprite in sprites {
                    stretched(sprite, left, f32::MAX, 0.0, scale);
                }
            }
        }
        Easing::Edge { right } => {
            for sprite in sprites {
                if !right {
                    sprite.rect[0] += off;
                }
                sprite.rect[2] = (sprite.rect[2] + if right { off } else { -off }).max(0.0);
            }
        }
        Easing::Down { bottom } => {
            for sprite in sprites {
                if !bottom {
                    sprite.rect[1] += off;
                }
                sprite.rect[3] = (sprite.rect[3] + if bottom { off } else { -off }).max(0.0);
            }
        }
        Easing::Arc => {
            let to = value.clamp(0.0, 1.0);
            sprites[0].uv[2] = to;
            if to <= 0.001 {
                sprites[0].color = [0.0; 4];
            }
        }
    }
}

/// A track pulled `by` past an end, its sprites widened that way.
pub fn pulled_sprites(track: [f32; 4], by: f32, sprites: &mut [Sprite]) {
    let scale = (track[2] + by.abs()) / track[2].max(1.0);
    for sprite in sprites {
        stretched(sprite, track[0], track[2], by.min(0.0), scale);
    }
}

/// Time running out across a frame, draining toward its start.
#[derive(Clone)]
pub struct Countdown {
    /// Changes with each pause and resume.
    pub key: SharedString,
    pub rect: [f32; 4],
    pub left: f32,
    /// Zero while paused.
    pub running: Duration,
    pub color: u32,
    pub opacity: f32,
    /// What cuts it off besides its rect.
    pub clip: Option<[f32; 4]>,
}

/// What scrolls inside `rect`, by up to `reach`. What it holds is laid out once, at `painted`; a
/// scroll moves it, cuts it off and fades its edges as it is drawn, unless it holds something drawn
/// apart from its sprites, which is laid out again.
pub struct Scrolling {
    pub key: SharedString,
    pub rect: [f32; 4],
    pub reach: f32,
    /// Keeps its end in view as more arrives, while scrolled to it.
    pub follows: bool,
    /// The sprites of what it holds.
    pub from: usize,
    pub to: usize,
    /// What scrolls around it.
    pub parent: Option<usize>,
    /// How far down it was scrolled when laid out.
    pub painted: f32,
    /// Where it starts when nothing scrolled it yet.
    pub start: f32,
    /// How far down it goes, wheel or not.
    pub most: f32,
    /// Scrolled by its owner rather than the wheel.
    pub fixed: bool,
    /// What of it shows when laid out, moving with what scrolls around it.
    pub clip: [f32; 4],
    /// How far its edges fade, if they do.
    pub soft: Option<f32>,
    /// How far past its edges what it holds is drawn.
    pub spill: f32,
    /// How far it scrolls from where it was laid out before it has to be laid out again.
    pub redraws_after: f32,
    /// Holds something drawn apart from its sprites, so a scroll lays it out again.
    pub rebuilds: bool,
    /// How far what it holds has moved since laid out.
    pub moved: f32,
    /// How far it has moved itself, with what scrolls around it.
    pub carried: f32,
    /// What of it shows now.
    pub seen: [f32; 4],
}

impl Scrolling {
    /// What it holds is drawn within this, `above` and `below` being how strongly its top and
    /// bottom edges fade.
    fn drawn_within(&self, above: f32, below: f32) -> [f32; 4] {
        let [left, top, right, bottom] = self.seen;
        [
            left - self.spill,
            top - self.spill * (1.0 - above),
            right + self.spill,
            bottom + self.spill * (1.0 - below),
        ]
    }

    /// How far down it is scrolled now.
    pub fn now(&self, offsets: &HashMap<SharedString, f32>) -> f32 {
        if self.fixed {
            self.painted
        } else {
            offsets
                .get(&self.key)
                .copied()
                .unwrap_or(self.start)
                .min(self.most)
        }
    }
}

/// A track the pointer can drag along.
pub struct Sliding {
    pub key: u64,
    pub rect: [f32; 4],
    /// What of it shows, and so takes the pointer.
    pub seen: [f32; 4],
    pub on_change: OnChange,
    /// The ease of its fill.
    pub fill: Option<(u64, f32)>,
    pub from: usize,
    pub to: usize,
}

/// Sprites `from` to `to` on their way, laid out on whole pixels, this far from there.
pub struct Floating {
    pub from: usize,
    pub to: usize,
    pub off: (f32, f32),
}

#[derive(Default)]
pub struct Built {
    pub floating: Vec<Floating>,
    pub width: f32,
    pub height: f32,
    pub sprites: Vec<Sprite>,
    pub charts: Vec<Chart>,
    pub scrolling: Vec<Scrolling>,
    pub hits: Vec<Hit>,
    /// Glass that always shows, by the node it is under, its sprite and its tone.
    pub glazed: Vec<(u64, usize, super::glass::Tone)>,
    pub sliding: Vec<Sliding>,
    pub countdowns: Vec<Countdown>,
    pub marquees: Vec<Marquee>,
    pub pulses: Vec<Pulse>,
    pub eases: Vec<Ease>,
    pub morphs: Vec<MorphText>,
    pub rises: Vec<Rise>,
    /// What each place shows now, for the next time it is built.
    pub texts: HashMap<u64, Shown>,
    pub surfaces: Vec<Surface>,
    pub beams: Vec<Beamed>,
    /// The sprites of each anchored part.
    pub anchored: HashMap<SharedString, (usize, usize)>,
    /// Sprites from here on are drawn by the surfaces, over everything, past the island's edge.
    pub above: Option<usize>,
    /// Where what hangs past the island's edge reaches.
    pub reaches: Vec<[f32; 4]>,
    /// Where each caret is, with what cuts it off.
    pub carets: Vec<([f32; 4], Option<[f32; 4]>)>,
    /// Where each anchored part came out, for what opens from it.
    pub anchors: HashMap<SharedString, [f32; 4]>,
    /// The anchored parts that scroll: what they scroll in, and where they were laid out.
    pub scrolled_anchors: HashMap<SharedString, (usize, [f32; 4])>,
    pub reveals: Vec<Reveal>,
    /// Sprites that fade in and out, each from and to.
    pub pulsing: Vec<(usize, usize)>,
    /// A view growing out of a part of the one it replaces, and how far.
    pub grow: Option<(Grow, f32)>,
    /// The sprites that may show where things are scrolled to, in order; all of them when none.
    pub kept: Option<Vec<u32>>,
}

/// How far past what shows of a scrolling area its sprites are still drawn, so whatever moves them
/// a little, such as a pull past the end or a rise, never brings in one left out.
const KEPT_REACH: f32 = 256.0;

/// Where the sprites a panel keeps land among those it draws.
#[derive(Clone, Copy)]
pub struct Kept<'a>(pub Option<&'a [u32]>);

impl Kept<'_> {
    /// Where the kept ones of sprites `from` to `to` are.
    pub fn range(&self, from: usize, to: usize) -> std::ops::Range<usize> {
        match self.0 {
            None => from..to,
            Some(kept) => {
                let at = |index: usize| kept.partition_point(|&kept| (kept as usize) < index);
                at(from)..at(to)
            }
        }
    }

    /// Where sprites `from` to `to` are, if all of them are kept.
    pub fn whole(&self, from: usize, to: usize) -> Option<std::ops::Range<usize>> {
        let range = self.range(from, to);
        (range.len() == to.saturating_sub(from)).then_some(range)
    }

    pub fn at(&self, index: usize) -> Option<usize> {
        match self.0 {
            None => Some(index),
            Some(kept) => kept.binary_search(&(index as u32)).ok(),
        }
    }
}

fn shifted([left, top, right, bottom]: [f32; 4], by: f32) -> [f32; 4] {
    [left, top + by, right, bottom + by]
}

/// `at` is where the glyph's middle is across a slot `slot` wide; 1 clear of both edges.
pub fn edge_fade(at: f32, slot: f32) -> f32 {
    smoothstep((slot - at) / MARQUEE_FADE).min(smoothstep(at / MARQUEE_FADE))
}

/// How far it has glided in `seconds`, for how much its start edge fades.
pub fn glided(seconds: f32) -> f32 {
    (seconds * MARQUEE_SPEED / MARQUEE_FADE).clamp(0.0, 1.0)
}

/// `seconds` on the shared clock; `start` is how much its start edge fades, 0 to 1.
pub fn marquee_sprites(marquee: &Marquee, seconds: f32, start: f32, out: &mut Vec<Sprite>) {
    let [x, y, slot, h] = marquee.rect;
    let cycle = marquee.width + MARQUEE_GAP;
    let moved = (seconds * MARQUEE_SPEED) % cycle;
    let own = [x, y, x + slot, y + h];
    let clip = marquee.clip.map_or(own, |outer| overlap(own, outer));
    for pass in 0..2 {
        let shift = pass as f32 * cycle - moved;
        for sprite in &marquee.sprites {
            let at = sprite.rect[0] - x + shift + sprite.rect[2] / 2.0;
            let shown = smoothstep((slot - at) / MARQUEE_FADE)
                .min(1.0 - start * (1.0 - smoothstep(at / MARQUEE_FADE)));
            if shown > 0.01 {
                out.push(
                    sprite
                        .moved(shift, 0.0)
                        .faded(shown * marquee.fade)
                        .within(clip),
                );
            }
        }
    }
}

/// Fully lit most of the cycle, easing out and back.
pub fn caret_sprite(rect: [f32; 4], clip: Option<[f32; 4]>, seconds: f32) -> Sprite {
    let t = (seconds / 1.1).fract();
    let opacity = ((t * std::f32::consts::TAU).cos() * 1.6).clamp(-1.0, 1.0) * 0.5 + 0.5;
    let sprite = Sprite::shape(rect, color(crate::theme::ACCENT), rect[2], 2.0).faded(opacity);
    sprite.within_any(clip)
}

/// `phase` is how far the newest sample has scrolled in, 0 to 1. Relative to the panel.
pub fn chart_sprites(chart: &Chart, phase: f32, pixel: f32, out: &mut Vec<Sprite>) {
    let [x0, y0, w, h] = chart.rect;
    let phase = phase.clamp(0.0, 1.0);
    let bottom = y0 + h;
    let own = [x0, y0, x0 + w, bottom];
    let clip = chart.clip.map_or(own, |outer| overlap(own, outer));
    let first = out.len();
    out.push(Sprite::shape(
        [x0, bottom - pixel, w, pixel],
        tinted(TINT, BASELINE_ALPHA),
        0.0,
        2.0,
    ));
    let floor = bottom - LINE / 2.0;
    for (index, series) in chart.series.iter().enumerate() {
        let values = &series.values;
        if values.len() < 2 {
            continue;
        }
        let y = |value: f32, max: f32| {
            floor - (value / max.max(f32::EPSILON)).clamp(0.0, 1.0) * (h - LINE)
        };
        let (points, history) = history_points(values, series.max, card::SLOTS, phase, x0, w, &y);
        if index == 0 {
            let tint = tinted(series.color, FILL_ALPHA);
            for pair in points[points.len() - history..].windows(2) {
                out.push(Sprite::area(pair[0], pair[1], bottom, tint));
            }
        }
        let tint = color(series.color);
        for pair in points.windows(2) {
            out.push(Sprite::line(pair[0], pair[1], LINE, tint));
        }
    }
    for sprite in &mut out[first..] {
        *sprite = sprite.within(clip).faded(chart.fade);
    }
}

/// `gone` is the share of its time since it last changed. Relative to the panel. A soft glow along
/// the frame's bottom edge, the same on every frame however tall, fading as it runs out so its last
/// stretch never lingers as a blot.
impl Countdown {
    /// Moves it, and what cuts it off with it.
    pub fn shift(&mut self, (x, y): (f32, f32)) {
        self.rect[0] += x;
        self.rect[1] += y;
        if let Some([left, top, right, bottom]) = &mut self.clip {
            *left += x;
            *right += x;
            *top += y;
            *bottom += y;
        }
    }
}

pub fn countdown_sprites(countdown: &Countdown, gone: f32, out: &mut Vec<Sprite>) {
    const SIGMA: f32 = 16.0;
    const THICK: f32 = 30.0;
    const SHOWN: f32 = 16.0;
    const START: f32 = 10.0;
    const END: f32 = 28.0;
    const ALPHA: u8 = 0x8c;
    /// Shorter than this, the bar fades as it goes, so its blur never shows as a blot.
    const FADE_FROM: f32 = 2.0 * THICK;
    let [x, y, w, h] = countdown.rect;
    let left = countdown.left * (1.0 - gone.clamp(0.0, 1.0));
    let length = (w - START - END) * left;
    if length <= 0.0 {
        return;
    }
    out.push(
        Sprite::blurred(
            [x + START, y + h - SHOWN, length, THICK],
            tinted(countdown.color, ALPHA),
            PANEL_RADIUS,
            SIGMA,
        )
        .within([x, y, x + w, y + h])
        .within_any(countdown.clip)
        .faded(countdown.opacity * (length / FADE_FROM).min(1.0)),
    );
}

impl Built {
    /// Whether what scrolls in `key` has to be laid out again to show it where `offsets` say.
    pub fn outscrolled(&self, key: &SharedString, offsets: &HashMap<SharedString, f32>) -> bool {
        self.scrolling.iter().any(|area| {
            &area.key == key
                && (area.rebuilds || (area.now(offsets) - area.painted).abs() > area.redraws_after)
        })
    }

    /// Moves what scrolls to where `offsets` say, and what answers the pointer with it.
    pub fn rescroll(&mut self, offsets: &HashMap<SharedString, f32>) {
        for index in 0..self.scrolling.len() {
            let (carried, outer) = match self.scrolling[index].parent {
                Some(parent) => {
                    let parent = &self.scrolling[parent];
                    (parent.moved, Some(parent.seen))
                }
                None => (0.0, None),
            };
            let area = &mut self.scrolling[index];
            area.moved = area.painted - area.now(offsets) + carried;
            area.carried = carried;
            let clip = shifted(area.clip, carried);
            area.seen = outer.map_or(clip, |outer| overlap(clip, outer));
        }
        for hit in &mut self.hits {
            let Some(area) = hit.area.and_then(|area| self.scrolling.get(area)) else {
                continue;
            };
            let [x, y, w, h] = hit.raw;
            let [left, top, right, bottom] =
                overlap([x, y + area.moved, x + w, y + area.moved + h], area.seen);
            hit.rect = [left, top, (right - left).max(0.0), (bottom - top).max(0.0)];
        }
        for (key, (area, [x, y, w, h])) in &self.scrolled_anchors {
            if let (Some(area), Some(anchor)) =
                (self.scrolling.get(*area), self.anchors.get_mut(key))
            {
                *anchor = [*x, y + area.moved, *w, *h];
            }
        }
        self.cull();
    }

    /// Leaves out what is scrolled far out of sight, unless a view is growing, which moves all of
    /// it.
    fn cull(&mut self) {
        self.kept = None;
        if self.grow.is_some() || self.scrolling.is_empty() {
            return;
        }
        let above = self
            .above
            .unwrap_or(self.sprites.len())
            .min(self.sprites.len());
        let mut owner = vec![u32::MAX; above];
        for (index, area) in self.scrolling.iter().enumerate() {
            owner[area.from.min(above)..area.to.min(above)].fill(index as u32);
        }
        let kept: Vec<u32> = (0..self.sprites.len())
            .filter(|&at| {
                let Some(area) = owner
                    .get(at)
                    .and_then(|&owner| self.scrolling.get(owner as usize))
                else {
                    return true;
                };
                let [_, y, _, h] = self.sprites[at].rect;
                let top = y + area.moved;
                top + h > area.seen[1] - KEPT_REACH && top < area.seen[3] + KEPT_REACH
            })
            .map(|at| at as u32)
            .collect();
        if kept.len() < self.sprites.len() {
            self.kept = Some(kept);
        }
    }

    /// The sprites it keeps, as [`Kept`] finds them.
    pub fn kept(&self) -> Kept<'_> {
        Kept(self.kept.as_deref())
    }

    /// What scrolls around `area`, and all around that, holds something drawn apart from its
    /// sprites, so a scroll lays it out again.
    pub fn rebuilds(&mut self, mut area: Option<usize>) {
        while let Some(at) = area {
            let scrolling = &mut self.scrolling[at];
            scrolling.rebuilds = true;
            area = scrolling.parent;
        }
    }

    /// `own` is the sprites of this panel it keeps; moves, cuts off and fades what scrolls in them.
    pub fn scroll_sprites(&self, offsets: &HashMap<SharedString, f32>, own: &mut [Sprite]) {
        let len = own.len();
        let kept = self.kept();
        let within = |area: &Scrolling| {
            let range = kept.range(area.from, area.to);
            range.start.min(len)..range.end.min(len)
        };
        for area in &self.scrolling {
            let by = area.moved - area.carried;
            if by != 0.0 {
                for sprite in &mut own[within(area)] {
                    *sprite = sprite.moved(0.0, by);
                }
            }
        }
        for area in self.scrolling.iter().rev() {
            let edges = area.soft.and_then(|reach| {
                let above = area.now(offsets).min(reach);
                let shown = |past: f32| (past / super::node::EDGE_RAMP).clamp(0.0, 1.0);
                let top = area.rect[1] + area.carried;
                let edges = [top, shown(above), top + area.rect[3], shown(reach - above)];
                (edges[1] > 0.0 || edges[3] > 0.0).then_some(edges)
            });
            let seen = area.drawn_within(
                edges.map_or(0.0, |edges| edges[1]),
                edges.map_or(0.0, |edges| edges[3]),
            );
            for sprite in &mut own[within(area)] {
                *sprite = sprite.within(seen);
                if let Some(edges) = edges {
                    *sprite = sprite.fading(edges);
                }
            }
        }
    }

    /// What is under `local`, innermost first.
    pub fn under(&self, local: (f32, f32)) -> impl Iterator<Item = &Hit> {
        self.hits
            .iter()
            .enumerate()
            .rev()
            .filter(move |(index, hit)| {
                inside(hit.rect, local)
                    && !self.surfaces.iter().any(|surface| {
                        !surface.live && (surface.hits.0..surface.hits.1).contains(index)
                    })
            })
            .map(|(_, hit)| hit)
    }

    pub fn track_at(&self, local: (f32, f32)) -> Option<&Sliding> {
        let covered = self.under(local).any(|hit| hit.blocks);
        let above = self.above.unwrap_or(usize::MAX);
        self.sliding
            .iter()
            .rev()
            .find(|track| inside(track.seen, local) && (!covered || track.from >= above))
    }

    /// The innermost hit under `local` that `wanted` picks, unless one that blocks is over it.
    pub fn answering(&self, local: (f32, f32), wanted: impl Fn(&Hit) -> bool) -> Option<&Hit> {
        self.under(local)
            .find(|hit| wanted(hit) || hit.blocks)
            .filter(|hit| wanted(hit))
    }
}

#[cfg(test)]
#[path = "panel_test.rs"]
mod tests;
