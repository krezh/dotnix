//! The island's own menus, such as a tray item's, hanging below the bar.

use std::time::Instant;

use super::{
    carry::{Home, Mark},
    glass::{Glass, Tone},
    node::{EDGE_RAMP, MEDIUM, SEMIBOLD},
    paint::{Framing, Painter},
    renderer::{Gpu, Sprite, inside},
    widget::tinted,
};
use crate::{
    math::color,
    menu::{Fetch, MAX_W, MenuIcon, MenuNode},
    spring::{Spring, Wheel},
    stage::{CONTENT_DRIFT, CONTENT_IN, CONTENT_OUT, SHAPE_SPRING},
    theme::{ACCENT, CONTROL_ALPHA, OVERLAY2, SUBTEXT1, SURFACE1, TEXT},
    ui::{CONTROL_RADIUS, PANEL_RADIUS, SMALL_SIZE},
};

/// How wide a menu starts and ends, as a share of its width.
const BULGE: f32 = 0.6;
const ENTRY_H: f32 = 28.0;
const SEPARATOR_H: f32 = 9.0;
const PAD: f32 = PANEL_RADIUS - CONTROL_RADIUS;
const LEAST_H: f32 = 5.0 * ENTRY_H;

/// How softly an open menu blends into the bar; the shape is the bar's own there.
pub const SOFT_OPEN: f32 = 12.0;
/// How softly it blends as it has all but melted into the bar.
const SOFT_MELTED: f32 = 36.0;
/// How much rounder its corners grow as it melts.
const MELT_ROUNDING: f32 = 14.0;
const MIN_W: f32 = 160.0;
const SIDE: f32 = 8.0;
const CHECK_W: f32 = 22.0;
/// The hover's key for the row back out of a submenu; the others go by their place.
const BACK: usize = usize::MAX;
/// The rows as the list the hover slides along.
const ROWS: usize = usize::MAX - 1;
/// The row of icons across the top, as the list the hover slides along; each icon's hover and its
/// chosen fill go by its place after these.
const ICONS: usize = usize::MAX - 2;
const ICON_KEYS: usize = usize::MAX / 4;
const CHOSEN_KEYS: usize = usize::MAX / 2;
const STRIP_H: f32 = 30.0;
const ICON_W: f32 = 34.0;
const ICON: f32 = 18.0;

#[derive(Clone, Copy)]
pub enum Action {
    Enter(usize),
    Back,
    Pick(i32),
    /// The icon in that place across the top.
    Icon(usize),
}

struct StripIcon {
    icon: MenuIcon,
    /// How much of its room it takes, from 0 to 1, as it comes and goes.
    width: Spring,
    gone: bool,
}

/// The row of icons across the top of a menu, such as the tray's folded apps. Right-clicking one
/// opens its menu below the row; the row stays.
struct Strip {
    icons: Vec<StripIcon>,
    /// Whose menu shows below it.
    chosen: Option<String>,
    shown: Spring,
}

struct Row {
    rect: [f32; 4],
    action: Option<Action>,
}

/// What showed before, fading out as the new contents come in.
struct Leaving {
    node: MenuNode,
    sub: bool,
    width: f32,
    scrolled: f32,
    opacity: Spring,
}

pub struct Menu {
    pub source: String,
    root: MenuNode,
    path: Vec<usize>,
    pub pick: Box<dyn Fn(i32)>,
    anchor: Spring,
    drawn_anchor: Option<f32>,
    open: bool,
    w: Spring,
    h: Spring,
    content: Spring,
    leaving: Option<Leaving>,
    /// How wide what is showing was last drawn.
    width: f32,
    /// How tall it was last told to be while open, to tell how far it has melted.
    tall: f32,
    scrolled: f32,
    wheel: Option<Wheel>,
    reach: f32,
    rows: Vec<Row>,
    /// The hover on the rows showing.
    glass: Glass<usize>,
    pub rect: [f32; 4],
    strip: Option<Strip>,
    /// Closes once the pointer has left it and what opened it.
    pub leaves: bool,
    /// Its icons as placed this frame, for the island to carry them in and out.
    pub marks: Vec<Mark>,
    /// Icons the island is carrying, which it leaves out.
    pub hidden: Vec<String>,
}

/// Rows coming in or going out, `shown` of the way there.
fn drift(sprites: &mut [Sprite], shown: f32, scale: f32) {
    for sprite in sprites {
        *sprite = sprite
            .glided((0.0, 0.0), (0.0, -(1.0 - shown) * CONTENT_DRIFT), scale)
            .faded(shown);
    }
}

fn cut([x, y, w, h]: [f32; 4], top: f32, bottom: f32) -> Option<[f32; 4]> {
    let (from, to) = (y.max(top), (y + h).min(bottom));
    (to > from).then_some([x, from, w, to - from])
}

impl Menu {
    pub fn new(source: String, root: MenuNode, pick: Box<dyn Fn(i32)>, anchor: f32) -> Self {
        Self {
            source,
            root,
            path: Vec::new(),
            pick,
            anchor: Spring::new(anchor, SHAPE_SPRING, 0.1),
            drawn_anchor: None,
            open: true,
            w: Spring::new(0.0, SHAPE_SPRING, 0.1),
            h: Spring::new(0.0, SHAPE_SPRING, 0.1),
            content: Spring::new(0.0, CONTENT_OUT, 0.002),
            leaving: None,
            width: 0.0,
            tall: 0.0,
            scrolled: 0.0,
            wheel: None,
            reach: 0.0,
            rows: Vec::new(),
            glass: Glass::default(),
            rect: [0.0; 4],
            strip: None,
            leaves: false,
            marks: Vec::new(),
            hidden: Vec::new(),
        }
    }

    /// A menu of `icons` in a row, and nothing below them until one is opened.
    pub fn of_icons(source: String, icons: &[MenuIcon], anchor: f32) -> Self {
        let mut menu = Self::new(source, MenuNode::empty(), Box::new(|_| {}), anchor);
        menu.hang_icons(icons);
        menu
    }

    /// Turns into a menu of `icons`, from wherever this one has got to.
    pub fn replace_icons(&mut self, source: String, icons: &[MenuIcon], anchor: f32) {
        self.replace(source, MenuNode::empty(), Box::new(|_| {}), anchor);
        self.hang_icons(icons);
    }

    fn hang_icons(&mut self, icons: &[MenuIcon]) {
        let mut shown = Spring::new(0.0, CONTENT_IN, 0.002);
        shown.retarget(1.0, CONTENT_IN);
        self.strip = Some(Strip {
            icons: icons
                .iter()
                .map(|icon| StripIcon {
                    icon: icon.clone(),
                    width: Spring::new(1.0, SHAPE_SPRING, 0.002),
                    gone: false,
                })
                .collect(),
            chosen: None,
            shown,
        });
        self.leaves = true;
    }

    /// Keeps it hanging from `anchor` as what it hangs from moves.
    pub fn follow(&mut self, anchor: f32) {
        if (self.anchor.target() - anchor).abs() > 0.01 {
            self.anchor.retarget(anchor, SHAPE_SPRING);
        }
    }

    /// The keys of the icons in its row.
    pub fn icon_keys(&self) -> impl Iterator<Item = &str> {
        self.strip
            .iter()
            .flat_map(|strip| strip.icons.iter().map(|kept| kept.icon.key.as_str()))
    }

    /// Whether it shows a row of icons.
    pub fn has_icons(&self) -> bool {
        self.strip.is_some()
    }

    /// Keeps its row in step with `icons`: new ones open up a place, and ones no longer there
    /// close theirs. One whose menu shows that leaves takes its menu with it.
    pub fn sync_icons(&mut self, icons: &[MenuIcon]) {
        let Some(strip) = &mut self.strip else {
            return;
        };
        for kept in &mut strip.icons {
            match icons.iter().find(|icon| icon.key == kept.icon.key) {
                Some(icon) => {
                    kept.icon = icon.clone();
                    if kept.gone {
                        kept.gone = false;
                        kept.width.retarget(1.0, SHAPE_SPRING);
                    }
                }
                None if !kept.gone => {
                    kept.gone = true;
                    kept.width.retarget(0.0, SHAPE_SPRING);
                }
                None => {}
            }
        }
        for icon in icons {
            if strip.icons.iter().all(|kept| kept.icon.key != icon.key) {
                let mut width = Spring::new(0.0, SHAPE_SPRING, 0.002);
                width.retarget(1.0, SHAPE_SPRING);
                strip.icons.push(StripIcon {
                    icon: icon.clone(),
                    width,
                    gone: false,
                });
            }
        }
        let chosen_gone = strip.chosen.as_ref().is_some_and(|chosen| {
            strip
                .icons
                .iter()
                .any(|kept| kept.gone && kept.icon.key == *chosen)
        });
        if chosen_gone {
            self.unchoose();
        }
    }

    /// The icon in place `index`, if it is still there.
    pub fn icon(&self, index: usize) -> Option<&MenuIcon> {
        self.strip
            .as_ref()?
            .icons
            .get(index)
            .filter(|kept| !kept.gone)
            .map(|kept| &kept.icon)
    }

    /// Whether the menu of the icon `key` shows below the row.
    pub fn is_chosen(&self, key: &str) -> bool {
        self.strip
            .as_ref()
            .is_some_and(|strip| strip.chosen.as_deref() == Some(key))
    }

    /// Back to only the row.
    pub fn unchoose(&mut self) {
        let Some(strip) = &mut self.strip else {
            return;
        };
        if strip.chosen.take().is_none() {
            return;
        }
        self.swap();
        self.root = MenuNode::empty();
        self.path.clear();
        self.pick = Box::new(|_| {});
    }

    /// Shows `menu` below the row, as the icon `key`'s.
    pub fn choose(&mut self, key: &str, menu: MenuNode) {
        let Some(icon) = self.strip.as_ref().and_then(|strip| {
            strip
                .icons
                .iter()
                .find(|kept| !kept.gone && kept.icon.key == key)
                .map(|kept| kept.icon.clone())
        }) else {
            return;
        };
        self.swap();
        self.root = menu;
        self.path.clear();
        self.pick = Box::new(move |id| (icon.pick)(id));
        if let Some(strip) = &mut self.strip {
            strip.chosen = Some(key.to_owned());
        }
    }

    /// Where the icon in place `index` was last drawn.
    pub fn icon_rect(&self, index: usize) -> Option<[f32; 4]> {
        self.rows.iter().find_map(|row| match row.action {
            Some(Action::Icon(at)) if at == index => Some(row.rect),
            _ => None,
        })
    }

    /// What asks for the icon `key`'s menu.
    pub fn fetch(&self, key: &str) -> Option<Fetch> {
        self.strip
            .as_ref()?
            .icons
            .iter()
            .find(|kept| kept.icon.key == key)
            .and_then(|kept| kept.icon.entries.clone())
    }

    /// The name of the icon under `at`, for its tip.
    pub fn tip_at(&self, at: (f32, f32)) -> Option<String> {
        let (_, action) = self.action_at(at)?;
        match action {
            Action::Icon(index) => self.icon(index).map(|icon| icon.label.clone()),
            _ => None,
        }
    }

    /// Turns into another menu, from wherever this one has got to.
    pub fn replace(&mut self, source: String, root: MenuNode, pick: Box<dyn Fn(i32)>, anchor: f32) {
        if self.h.value() >= 0.5 {
            self.swap();
            if self.anchor.is_settled()
                && let Some(drawn) = self.drawn_anchor
            {
                self.anchor.reset(drawn);
            }
            self.anchor.retarget(anchor, SHAPE_SPRING);
        } else {
            self.leaving = None;
            self.w.reset(0.0);
            self.h.reset(0.0);
            self.anchor.reset(anchor);
            self.drawn_anchor = None;
            self.content.reset(0.0);
            self.scrolled = 0.0;
            self.wheel = None;
            self.glass = Glass::default();
        }
        self.source = source;
        self.root = root;
        self.path.clear();
        self.pick = pick;
        self.open = true;
        self.strip = None;
        self.leaves = false;
    }

    fn current(&self) -> &MenuNode {
        self.path.iter().fold(&self.root, |node, index| {
            node.children.get(*index).unwrap_or(node)
        })
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    fn swap(&mut self) {
        let current = self.content.value();
        let keep_leaving = self
            .leaving
            .as_ref()
            .is_some_and(|leaving| leaving.opacity.value() >= current);
        if !keep_leaving && current > 0.001 {
            let mut opacity = Spring::new(current, CONTENT_OUT, 0.002);
            opacity.retarget(0.0, CONTENT_OUT);
            self.leaving = Some(Leaving {
                node: self.current().clone(),
                sub: !self.path.is_empty(),
                width: self.width,
                scrolled: self.scrolled,
                opacity,
            });
        } else if let Some(leaving) = &mut self.leaving {
            leaving.opacity.retarget(0.0, CONTENT_OUT);
        }
        self.content.reset(0.0);
        self.scrolled = 0.0;
        self.wheel = None;
        self.glass = Glass::default();
    }

    pub fn scroll(&mut self, by: f32, touch: bool) {
        if touch {
            self.wheel = None;
            self.scrolled = (self.scrolled + by).clamp(0.0, self.reach);
        } else {
            self.wheel
                .get_or_insert_with(|| Wheel::new(self.scrolled))
                .turn(by, self.reach);
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.h.retarget(0.0, SHAPE_SPRING);
        self.w.retarget(self.w.target() * BULGE, SHAPE_SPRING);
        self.content.retarget(0.0, CONTENT_OUT);
        if let Some(leaving) = &mut self.leaving {
            leaving.opacity.retarget(0.0, CONTENT_OUT);
        }
        if let Some(strip) = &mut self.strip {
            strip.shown.retarget(0.0, CONTENT_OUT);
        }
    }

    pub fn is_gone(&self) -> bool {
        !self.open && self.h.value() <= 0.5 && self.is_settled()
    }

    pub fn is_settled(&self) -> bool {
        self.w.is_settled()
            && self.wheel.is_none()
            && self.h.is_settled()
            && self.anchor.is_settled()
            && self.content.is_settled()
            && self.leaving.is_none()
            && self.glass.is_settled()
            && (!self.open || self.h.target() > 0.0)
            && self.strip.as_ref().is_none_or(|strip| {
                strip.shown.is_settled() && strip.icons.iter().all(|kept| kept.width.is_settled())
            })
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        if let Some(wheel) = &mut self.wheel
            && !wheel.advance(&mut self.scrolled, self.reach, dt, now)
        {
            self.wheel = None;
        }
        self.w.advance(dt, now);
        self.h.advance(dt, now);
        self.anchor.advance(dt, now);
        self.content.advance(dt, now);
        self.glass.advance(dt, now);
        if let Some(strip) = &mut self.strip {
            strip.shown.advance(dt, now);
            for kept in &mut strip.icons {
                kept.width.advance(dt, now);
            }
            strip
                .icons
                .retain(|kept| !(kept.gone && kept.width.is_settled()));
        }
        if let Some(leaving) = &mut self.leaving {
            leaving.opacity.advance(dt, now);
            if leaving.opacity.is_settled() {
                self.leaving = None;
            }
        }
    }

    pub fn enter(&mut self, index: usize) {
        if self
            .current()
            .children
            .get(index)
            .is_some_and(|node| !node.children.is_empty())
        {
            self.swap();
            self.path.push(index);
        }
    }

    pub fn back(&mut self) {
        if !self.path.is_empty() {
            self.swap();
            self.path.pop();
        }
    }

    /// The row under `at` that does something, with where it is.
    pub fn action_at(&self, at: (f32, f32)) -> Option<([f32; 4], Action)> {
        self.rows
            .iter()
            .find(|row| inside(row.rect, at))
            .and_then(|row| row.action.map(|action| (row.rect, action)))
    }

    fn size_of(
        node: &MenuNode,
        sub: bool,
        room: f32,
        painter: &mut Painter,
        scale: f32,
    ) -> (f32, f32) {
        let checks = node.children.iter().any(|child| child.toggle.is_some());
        let lead = if checks { CHECK_W } else { 0.0 };
        let mut widest: f32 = MIN_W - 2.0 * PAD;
        for child in node.children.iter().filter(|child| !child.separator) {
            let line = painter.line(&child.label, SMALL_SIZE, MEDIUM, scale);
            widest = widest.max(line.width + 2.0 * SIDE + lead + 16.0);
        }
        let width = (widest + 2.0 * PAD).min(MAX_W).min(room).ceil();
        let mut total = 2.0 * PAD + if sub { ENTRY_H + SEPARATOR_H } else { 0.0 };
        for child in &node.children {
            total += if child.separator {
                SEPARATOR_H
            } else {
                ENTRY_H
            };
        }
        (width, total)
    }

    /// Where it hangs this frame, between `left` and `right` from `bottom` to no lower than
    /// `lowest`, before anything is drawn round it.
    pub fn place(
        &mut self,
        (left, right, bottom, lowest): (f32, f32, f32, f32),
        painter: &mut Painter,
        scale: f32,
    ) {
        let sub = !self.path.is_empty();
        let (width, full) = match &self.strip {
            Some(strip) => {
                let icons: f32 = strip
                    .icons
                    .iter()
                    .map(|kept| ICON_W * kept.width.value().max(0.0))
                    .sum();
                let row = (icons + 2.0 * PAD).min(right - left);
                if self.current().children.is_empty() {
                    (row, STRIP_H + 2.0 * PAD)
                } else {
                    let (width, total) =
                        Self::size_of(self.current(), sub, right - left, painter, scale);
                    (width.max(row), total + STRIP_H + SEPARATOR_H)
                }
            }
            None => Self::size_of(self.current(), sub, right - left, painter, scale),
        };
        let total = full.min((lowest - bottom).max(LEAST_H));
        self.width = width;
        self.reach = full - total;
        self.scrolled = self.scrolled.min(self.reach);
        if self.open {
            self.tall = total;
            if self.h.value() < 0.5 {
                self.w.reset(width * BULGE);
            }
            if self.w.target() != width {
                self.w.retarget(width, SHAPE_SPRING);
            }
            if self.h.target() != total {
                self.h.retarget(total, SHAPE_SPRING);
            }
            if self.content.target() != 1.0 {
                self.content.retarget(1.0, CONTENT_IN);
            }
        }
        let (w, h) = (
            self.w.value().clamp(0.0, right - left),
            self.h.value().max(0.0),
        );
        let x = (self.anchor.value() - w / 2.0).clamp(left, (right - w).max(left));
        self.drawn_anchor = Some(x + w / 2.0);
        let x = (x * scale).round() / scale;
        self.rect = [x, bottom, w, h];
        self.marks.clear();
        if let Some(strip) = self.strip.as_ref().filter(|_| self.open) {
            for (cell, kept) in Self::cells(strip, (x, bottom), w) {
                if kept.gone {
                    continue;
                }
                let [left, top, width, height] = cell;
                self.marks.push(Mark {
                    key: kept.icon.key.clone(),
                    home: Home::Menu,
                    rect: [
                        left + (width - ICON) / 2.0,
                        top + (height - ICON) / 2.0,
                        ICON,
                        ICON,
                    ],
                    opacity: 1.0,
                    picture: kept.icon.picture.clone(),
                    sprites: (0, 0),
                });
            }
        }
    }

    /// Where each icon of the row sits in a menu at `x` from `bottom`, `width` wide: across its
    /// middle when the menu is wider than the row.
    fn cells(
        strip: &Strip,
        (x, bottom): (f32, f32),
        width: f32,
    ) -> impl Iterator<Item = ([f32; 4], &StripIcon)> {
        let row: f32 = strip
            .icons
            .iter()
            .map(|kept| ICON_W * kept.width.value().clamp(0.0, 1.0))
            .sum();
        let mut at = x + PAD + ((width - 2.0 * PAD - row) / 2.0).max(0.0);
        strip.icons.iter().map(move |kept| {
            let width = ICON_W * kept.width.value().clamp(0.0, 1.0);
            let cell = [at, bottom + PAD, width, STRIP_H];
            at += width;
            (cell, kept)
        })
    }

    /// As [`Self::place`] put it, `held` while a press holds the row under `pointer`.
    pub fn draw(
        &mut self,
        pointer: Option<(f32, f32)>,
        held: bool,
        painter: &mut Painter,
        gpu: &Gpu,
        scale: f32,
        out: &mut Vec<Sprite>,
    ) {
        let sub = !self.path.is_empty();
        let width = self.width;
        let [x, bottom, w, h] = self.rect;
        let clip = [x, bottom, x + w, bottom + h];
        let first = out.len();
        let mut glass = std::mem::take(&mut self.glass);
        glass.begin(pointer);
        let mut icon_rows = Vec::new();
        let spot = match &self.strip {
            Some(strip) => {
                let shown = strip.shown.value().clamp(0.0, 1.0);
                let from = out.len();
                let hovered = |rect: [f32; 4]| pointer.is_some_and(|at| inside(rect, at));
                for (index, (cell, kept)) in Self::cells(strip, (x, bottom), w).enumerate() {
                    if cell[2] < 0.5 {
                        continue;
                    }
                    let shape = Sprite::shape(cell, [0.0; 4], CONTROL_RADIUS, 2.0);
                    if strip.chosen.as_deref() == Some(kept.icon.key.as_str()) && !kept.gone {
                        out.push(glass.glazed(CHOSEN_KEYS + index, shape, held, Tone::Chosen));
                    }
                    let over = !kept.gone && hovered(cell);
                    out.extend(glass.lit(ICON_KEYS + index, Some(ICONS), shape, over, held));
                    if !self.hidden.contains(&kept.icon.key) {
                        let at = [
                            cell[0] + (cell[2] - ICON) / 2.0,
                            cell[1] + (STRIP_H - ICON) / 2.0,
                            ICON,
                            ICON,
                        ];
                        let drawn = out.len();
                        painter.picture(gpu, &kept.icon.picture, Framing::Contain, at, scale, out);
                        let cut = [cell[0], cell[1], cell[0] + cell[2], cell[1] + cell[3]];
                        for sprite in &mut out[drawn..] {
                            *sprite = sprite.within(cut);
                        }
                    }
                    if !kept.gone {
                        icon_rows.push(Row {
                            rect: cell,
                            action: Some(Action::Icon(index)),
                        });
                    }
                }
                if !self.current().children.is_empty() {
                    out.push(Sprite::shape(
                        [
                            x + PAD,
                            bottom + PAD + STRIP_H + 4.0,
                            width - 2.0 * PAD,
                            1.0,
                        ],
                        tinted(SURFACE1, CONTROL_ALPHA),
                        0.0,
                        2.0,
                    ));
                }
                drift(&mut out[from..], shown, scale);
                (x, bottom + STRIP_H + SEPARATOR_H)
            }
            None => (x, bottom),
        };
        let area = [x, spot.1, x + w, bottom + self.tall.max(h)];
        let pointer = pointer.filter(|at| at.1 >= area[1] && at.1 < bottom + h);
        let past = |past: f32| (past / EDGE_RAMP).clamp(0.0, 1.0);
        let edges = [
            area[1],
            past(self.scrolled),
            area[3],
            past(self.reach - self.scrolled),
        ];
        if let Some(leaving) = &self.leaving {
            let shown = leaving.opacity.value().clamp(0.0, 1.0);
            if shown > 0.001 {
                let from = out.len();
                let row_w = leaving.width - 2.0 * PAD;
                Self::paint_rows(
                    &leaving.node,
                    leaving.sub,
                    (spot.0, spot.1 - leaving.scrolled),
                    row_w,
                    None,
                    None,
                    painter,
                    gpu,
                    scale,
                    out,
                );
                drift(&mut out[from..], shown, scale);
                for sprite in &mut out[from..] {
                    *sprite = sprite.within(area);
                }
            }
        }
        let shown = self.content.value().clamp(0.0, 1.0);
        let from = out.len();
        self.rows = Self::paint_rows(
            self.current(),
            sub,
            (spot.0, spot.1 - self.scrolled),
            width - 2.0 * PAD,
            pointer,
            Some((&mut glass, held)),
            painter,
            gpu,
            scale,
            out,
        );
        glass.finish();
        self.glass = glass;
        if self.reach > 0.0 {
            self.rows
                .retain_mut(|row| match cut(row.rect, area[1], bottom + h) {
                    Some(rect) => {
                        row.rect = rect;
                        true
                    }
                    None => false,
                });
        }
        self.rows.extend(icon_rows);
        drift(&mut out[from..], shown, scale);
        if self.reach > 0.0 {
            for sprite in &mut out[from..] {
                *sprite = sprite.within(area).fading(edges);
            }
        }
        for sprite in &mut out[first..] {
            *sprite = sprite.within(clip);
        }
    }

    /// How rounded its corners are and how softly it blends into the bar. As it opens or closes it
    /// melts into the bar like a drop joining water, and the blend widens.
    pub fn blend(&self) -> (f32, f32) {
        let h = self.rect[3];
        let melt = if self.tall > 0.0 {
            1.0 - (h / self.tall).clamp(0.0, 1.0)
        } else {
            1.0
        };
        (
            PANEL_RADIUS + MELT_ROUNDING * melt,
            SOFT_OPEN + (SOFT_MELTED - SOFT_OPEN) * melt,
        )
    }

    /// With no `pointer`, nothing is hovered; with no `glass`, no hover shows. A press holds the
    /// row under the pointer while `glass` says so.
    #[allow(clippy::too_many_arguments)]
    fn paint_rows(
        node: &MenuNode,
        sub: bool,
        (x, bottom): (f32, f32),
        row_w: f32,
        pointer: Option<(f32, f32)>,
        mut glass: Option<(&mut Glass<usize>, bool)>,
        painter: &mut Painter,
        gpu: &Gpu,
        scale: f32,
        out: &mut Vec<Sprite>,
    ) -> Vec<Row> {
        let checks = node.children.iter().any(|child| child.toggle.is_some());
        let mut rows = Vec::new();
        let mut y = bottom + PAD;
        let (inner, text_x) = (x + PAD, x + PAD + SIDE);
        let hovered = |rect: [f32; 4]| pointer.is_some_and(|at| inside(rect, at));
        let mut hover = |key: usize, rect: [f32; 4], over: bool, out: &mut Vec<Sprite>| {
            if let Some((glass, held)) = &mut glass {
                let shape = Sprite::shape(rect, [0.0; 4], CONTROL_RADIUS, 2.0);
                out.extend(glass.lit(key, Some(ROWS), shape, over, *held));
            }
        };
        let text = |painter: &mut Painter,
                    words: &str,
                    size_weight: (f32, u16),
                    at: (f32, f32),
                    tint: u32,
                    out: &mut Vec<Sprite>| {
            let line = painter.line(words, size_weight.0, size_weight.1, scale);
            painter.text(
                gpu,
                &line,
                (at.0, at.1 + (ENTRY_H - size_weight.0 * 1.2) / 2.0),
                color(tint),
                scale,
                out,
            );
        };
        if sub {
            let rect = [inner, y, row_w, ENTRY_H];
            hover(BACK, rect, hovered(rect), out);
            text(
                painter,
                "‹",
                (SMALL_SIZE, MEDIUM),
                (text_x, y),
                SUBTEXT1,
                out,
            );
            text(
                painter,
                &node.label,
                (SMALL_SIZE, SEMIBOLD),
                (text_x + 14.0, y),
                TEXT,
                out,
            );
            rows.push(Row {
                rect,
                action: Some(Action::Back),
            });
            y += ENTRY_H;
            out.push(Sprite::shape(
                [inner, y + 4.0, row_w, 1.0],
                tinted(SURFACE1, CONTROL_ALPHA),
                0.0,
                2.0,
            ));
            y += SEPARATOR_H;
        }
        for (index, child) in node.children.iter().enumerate() {
            if child.separator {
                out.push(Sprite::shape(
                    [inner, y + 4.0, row_w, 1.0],
                    tinted(SURFACE1, CONTROL_ALPHA),
                    0.0,
                    2.0,
                ));
                y += SEPARATOR_H;
                continue;
            }
            let rect = [inner, y, row_w, ENTRY_H];
            hover(index, rect, child.enabled && hovered(rect), out);
            let mut at = text_x;
            if checks {
                if child.toggle == Some(true) {
                    text(painter, "✓", (SMALL_SIZE, MEDIUM), (at, y), ACCENT, out);
                }
                at += CHECK_W;
            }
            let tint = if child.enabled { TEXT } else { OVERLAY2 };
            text(
                painter,
                &child.label,
                (SMALL_SIZE, MEDIUM),
                (at, y),
                tint,
                out,
            );
            let submenu = !child.children.is_empty();
            if submenu {
                text(
                    painter,
                    "›",
                    (SMALL_SIZE, MEDIUM),
                    (inner + row_w - SIDE - 6.0, y),
                    SUBTEXT1,
                    out,
                );
            }
            let action = child.enabled.then_some(if submenu {
                Action::Enter(index)
            } else {
                Action::Pick(child.id)
            });
            rows.push(Row { rect, action });
            y += ENTRY_H;
        }
        rows
    }
}

#[cfg(test)]
#[path = "menu_test.rs"]
mod tests;
