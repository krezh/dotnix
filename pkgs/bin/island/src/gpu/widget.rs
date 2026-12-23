//! Lays a [`BarWidget`] out into sprites and the areas that answer the pointer, once, at the origin;
//! the island places the result, so a moving island reuses it.

use std::{collections::HashMap, time::Instant};

use super::{
    carry::{Home, Mark},
    node::{BOLD, MEDIUM, SEMIBOLD},
    paint::{Framing, Painter},
    panel::{MorphText, Shown, edge_fade, noted},
    renderer::{Gpu, Sprite},
};
use crate::{
    bar::{GLYPH, ICON_GAP, METER_H, METER_W, WIDGET_H},
    bar_widget::{BarWidget, Drip, Emphasis, Frame, Part, Press, Scroll},
    components::{
        button::BADGE_OVERHANG,
        marquee::{GAP as MARQUEE_GAP, SPEED as MARQUEE_SPEED},
    },
    math::color,
    menu::MenuIcon,
    panel::SharedString,
    picture::Picture,
    portrait::{Ink, Piece},
    theme::{ACCENT, BASE, FONT, SURFACE, TEXT, TINT, TRACK_ALPHA, with_alpha},
    time::monotonic_at,
    tooltip::Tooltip,
    ui::{CONTROL_RADIUS, SMALL_SIZE, TEXT_SIZE, TITLE_SIZE},
};

const BADGE_H: f32 = 17.0;
/// A badge with no count: a dot ringed in the bar's colour, reaching past the corner without
/// widening what it marks.
const DOT_H: f32 = 9.0;
const DOT_INNER: f32 = 5.0;
const DOT_OVERHANG: f32 = 3.0;
const BADGE_TEXT: f32 = 10.0;
/// A peek at what is folded away: two small pictures overlapped, the back one dimmed, the front
/// one ringed in the bar's glass so the two read apart.
const PEEK_W: f32 = 22.0;
const PEEK_H: f32 = 18.0;
const PEEK_SIDE: f32 = 13.0;
const PEEK_INSET: f32 = 1.0;
const PEEK_BACK: f32 = 0.55;
const PEEK_RING: f32 = 1.0;

pub fn tinted(tint: u32, alpha: u8) -> [f32; 4] {
    color_alpha(with_alpha(tint, alpha))
}

/// From a color packed as `0xrrggbbaa`, premultiplied.
pub fn color_alpha(rgba: u32) -> [f32; 4] {
    let [r, g, b, a] = rgba.to_be_bytes().map(|channel| f32::from(channel) / 255.0);
    [r * a, g * a, b * a, a]
}

/// How an area shows the pointer on it.
#[derive(Clone, Copy)]
pub enum Tint {
    None,
    /// The widget's control, in from its sides by the amount.
    Control(f32),
}

pub struct Hit {
    pub rect: [f32; 4],
    pub tint: Tint,
    pub tip: Option<Tooltip>,
    pub on_click: Option<Press>,
    pub on_right: Option<Press>,
    pub on_middle: Option<Press>,
    pub on_scroll: Option<Scroll>,
    /// A press on it leaves a menu open, as what opens one does.
    pub holds_press: bool,
    /// It shows it can be pressed.
    pub pressable: bool,
}

/// Where each run of widgets that share a surface sits, left and width, from widgets laid out in
/// a row from `start`, each whether it is grouped and how wide.
pub fn sets(widgets: impl Iterator<Item = (bool, f32)>, start: f32) -> Vec<(f32, f32)> {
    let mut found: Vec<(f32, f32)> = Vec::new();
    let (mut at, mut joined) = (start, false);
    for (grouped, width) in widgets {
        match found.last_mut() {
            Some(set) if grouped && joined => set.1 += width,
            _ if grouped => found.push((at, width)),
            _ => {}
        }
        joined = grouped;
        at += width;
    }
    found
}

#[derive(Default)]
pub struct Drawn {
    pub width: f32,
    pub sprites: Vec<Sprite>,
    /// Innermost last.
    pub hits: Vec<Hit>,
    /// Moves on its own, so needs drawing again after this long.
    pub moving: bool,
    pub morphs: Vec<MorphText>,
    /// Whether it is busy, and what the beam runs round.
    pub busy: Option<(bool, [f32; 4])>,
    /// What each text shows now, for the next time it is drawn.
    pub texts: HashMap<u64, Shown>,
    /// The pictures it names, for the island to carry between places.
    pub marks: Vec<Mark>,
    /// The icons a menu it hangs shows, with the menu's source.
    pub icons: Option<(String, Vec<MenuIcon>)>,
    /// A drop below it, with its middle across the widget.
    pub drip: Option<(f32, Drip)>,
    /// The line round its droplet's edge.
    pub rim: Option<(u32, f32)>,
    /// Its icons and texts, for the lock screen to take them along.
    pub pieces: Vec<Piece>,
    /// Where the first flowing part ends (sprite count, right edge) when there are several.
    pub lead: Option<(usize, f32)>,
    drawings: usize,
}

#[derive(Clone, Copy)]
struct Style {
    color: u32,
    small: bool,
}

pub struct Layout<'a> {
    pub painter: &'a mut Painter,
    pub gpu: &'a Gpu,
    pub scale: f32,
    pub hover_inset: f32,
    pub half: f32,
    pub grouped: bool,
    pub started: Instant,
    /// What each text showed the last time.
    pub before: &'a HashMap<u64, Shown>,
    /// Which widget on which output this is, for what it keeps in the atlas.
    pub owner: String,
}

fn weight(small: bool) -> u16 {
    if small { SEMIBOLD } else { MEDIUM }
}

fn size(small: bool) -> f32 {
    if small { SMALL_SIZE } else { TEXT_SIZE }
}

impl Layout<'_> {
    fn line(&mut self, text: &str, size: f32, weight: u16) -> std::rc::Rc<super::paint::Line> {
        self.painter.line(text, size, weight, self.scale)
    }

    fn count_width(&mut self) -> f32 {
        let wide = self.line("88", SMALL_SIZE, SEMIBOLD).width;
        wide.max(self.line("!", SMALL_SIZE, SEMIBOLD).width)
    }

    fn text_style(emphasis: &Emphasis) -> (f32, u16) {
        match emphasis {
            Emphasis::Title => (TITLE_SIZE, BOLD),
            Emphasis::Small => (SMALL_SIZE, MEDIUM),
            Emphasis::Label => (SMALL_SIZE, SEMIBOLD),
        }
    }

    fn width_of(&mut self, part: &Part, style: Style) -> f32 {
        match part {
            Part::Glyph(..) => GLYPH,
            Part::Picture(_, side) => *side,
            Part::Meter { .. } => METER_W,
            Part::Busy(_) | Part::Underline { .. } => 0.0,
            Part::Text { text, emphasis, .. } => {
                let (size, weight) = Self::text_style(emphasis);
                let steady: String = text
                    .chars()
                    .map(|glyph| if glyph.is_ascii_digit() { '0' } else { glyph })
                    .collect();
                let width = self.line(text, size, weight).width;
                width.max(self.line(&steady, size, weight).width).ceil()
            }
            Part::Count(text) => {
                let least = self.count_width();
                least.max(self.line(text, SMALL_SIZE, SEMIBOLD).width.ceil())
            }
            Part::Marquee { slot, .. } => *slot,
            Part::Plain(text) => self
                .line(text, size(style.small), weight(style.small))
                .width
                .ceil(),
            Part::Fixed(part) => self.width_of(part, style),
            Part::Cluster { parts, .. } => {
                let sum: f32 = parts.iter().map(|part| self.width_of(part, style)).sum();
                sum + ICON_GAP * parts.len().saturating_sub(1) as f32
            }
            Part::Badged { part, badge, .. } => {
                let counted = badge.as_ref().is_some_and(|(text, _)| !text.is_empty());
                self.width_of(part, style) + if counted { BADGE_OVERHANG } else { 0.0 }
            }
            Part::Pill { width, .. } => *width,
            Part::Widget(widget) => self.widget_width(widget, style),
            Part::Drawing(drawing) => drawing.side,
            Part::Peek { .. } => PEEK_W,
        }
    }

    fn flows(part: &Part) -> bool {
        !matches!(part, Part::Busy(_) | Part::Underline { .. })
    }

    /// How much of the gap before it a part takes.
    fn share(part: &Part) -> f32 {
        match part {
            Part::Widget(widget) => widget.share.unwrap_or(1.0),
            _ => 1.0,
        }
    }

    fn content_width(&mut self, parts: &[Part], gap: f32, style: Style) -> f32 {
        let mut sum = 0.0;
        let mut gaps = -1.0;
        for part in parts {
            if Self::flows(part) {
                sum += self.width_of(part, style);
                gaps += Self::share(part);
            }
        }
        sum + gap * f32::max(gaps, 0.0)
    }

    fn padding(&self, widget: &BarWidget) -> f32 {
        match widget.frame {
            Frame::Row => widget.padding.unwrap_or(0.0),
            Frame::Control => widget.padding.unwrap_or(self.half),
        }
    }

    fn style_of(widget: &BarWidget, style: Style) -> Style {
        Style {
            color: widget.color.unwrap_or(style.color),
            small: widget.small || style.small,
        }
    }

    fn widget_width(&mut self, widget: &BarWidget, style: Style) -> f32 {
        let style = Self::style_of(widget, style);
        match widget.width {
            Some(width) => width,
            None => {
                let content = self.content_width(&widget.parts, widget.gap.unwrap_or(0.0), style);
                (content + 2.0 * self.padding(widget)) * widget.share.unwrap_or(1.0)
            }
        }
    }

    pub fn draw(&mut self, widget: &BarWidget) -> Drawn {
        let style = Style {
            color: TEXT,
            small: false,
        };
        let mut drawn = Drawn {
            width: self.widget_width(widget, style),
            rim: widget.rim,
            ..Drawn::default()
        };
        self.place(widget, 0.0, style, &mut drawn);
        drawn
    }

    fn place(&mut self, widget: &BarWidget, x: f32, style: Style, drawn: &mut Drawn) {
        let style = Self::style_of(widget, style);
        let width = self.widget_width(widget, style);
        let gap = widget.gap.unwrap_or(0.0);
        let padding = self.padding(widget);
        let content = self.content_width(&widget.parts, gap, style);
        let mut at = if widget.start {
            x + padding
        } else {
            x + (width - content) / 2.0
        };
        let tint = match widget.frame {
            Frame::Control if !self.grouped => Tint::Control(self.hover_inset),
            _ => Tint::None,
        };
        drawn.hits.push(Hit {
            rect: [x, 0.0, width, WIDGET_H],
            tint,
            tip: widget.tip.clone(),
            on_click: widget.on_click.clone(),
            on_right: widget.on_right.clone(),
            on_middle: widget.on_middle.clone(),
            on_scroll: widget.on_scroll.clone(),
            holds_press: widget.holds_press,
            pressable: matches!(widget.frame, Frame::Control),
        });
        let first = drawn.sprites.len();
        let first_mark = drawn.marks.len();
        let glow = widget.parts.iter().find_map(|part| match part {
            Part::Peek { glow, .. } => Some(*glow),
            _ => None,
        });
        if let Some(glow) = glow.filter(|glow| *glow > 0.001) {
            let rect = [
                x + self.hover_inset,
                0.0,
                (width - 2.0 * self.hover_inset).max(0.0),
                WIDGET_H,
            ];
            let tint = color(ACCENT).map(|channel| channel * glow.min(1.0));
            drawn
                .sprites
                .push(Sprite::shape(rect, [0.0; 4], CONTROL_RADIUS, 2.0).glassed(
                    tint,
                    [rect[2] / 2.0, 0.0],
                    0.0,
                    false,
                ));
        }
        let mut flowing = 0usize;
        let mut first_lead = None;
        for part in &widget.parts {
            if Self::flows(part) {
                if flowing > 0 {
                    at += gap * Self::share(part);
                }
                let part_width = self.width_of(part, style);
                let from = drawn.sprites.len();
                self.part(part, at, style, drawn);
                if flowing == 0 {
                    first_lead = Some((drawn.sprites.len(), at + part_width));
                }
                if let (Some(key), Part::Picture(picture, side)) = (&widget.mark, part) {
                    drawn.marks.push(Mark {
                        key: key.clone(),
                        home: Home::Bar,
                        rect: [at, Self::middle(*side), *side, *side],
                        opacity: widget.opacity.unwrap_or(1.0),
                        picture: picture.clone(),
                        sprites: (from, drawn.sprites.len()),
                    });
                }
                at += part_width;
                flowing += 1;
            } else {
                self.overlay(part, x, width, drawn);
            }
        }
        if flowing > 1 && drawn.lead.is_none() && x == 0.0 {
            drawn.lead = first_lead;
        }
        for sprite in &mut drawn.sprites[first..] {
            if let Some(opacity) = widget.opacity {
                *sprite = sprite.faded(opacity);
            }
            if widget.clip {
                *sprite = sprite.within([x, 0.0, x + width, WIDGET_H]);
            }
        }
        if let Some(opacity) = widget.opacity {
            for mark in &mut drawn.marks[first_mark..] {
                mark.opacity *= opacity;
            }
        }
        if let Some(icons) = &widget.icons {
            drawn.icons = Some(icons.clone());
        }
        if let Some(drip) = &widget.drip {
            drawn.moving = true;
            drawn.drip = Some((x + width / 2.0, drip.clone()));
        }
    }

    /// The last two `pictures` at `x`, small and overlapped, grown from their middle by `swell`.
    fn peek(&mut self, pictures: &[(String, Picture)], swell: f32, x: f32, drawn: &mut Drawn) {
        let top = Self::middle(PEEK_H);
        let middle = (x + PEEK_W / 2.0, top + PEEK_H / 2.0);
        let shown = &pictures[pictures.len().saturating_sub(2)..];
        let count = shown.len();
        for (index, (key, picture)) in shown.iter().enumerate() {
            let front = index + 1 == count;
            let (left, upper) = if front && count > 1 {
                (
                    x + PEEK_W - PEEK_INSET - PEEK_SIDE,
                    top + PEEK_H - PEEK_INSET - PEEK_SIDE,
                )
            } else if count > 1 {
                (x + PEEK_INSET, top + PEEK_INSET)
            } else {
                (
                    x + (PEEK_W - PEEK_SIDE) / 2.0,
                    top + (PEEK_H - PEEK_SIDE) / 2.0,
                )
            };
            let rect = [
                middle.0 + (left - middle.0) * swell,
                middle.1 + (upper - middle.1) * swell,
                PEEK_SIDE * swell,
                PEEK_SIDE * swell,
            ];
            let from = drawn.sprites.len();
            let mut drawing = Vec::new();
            self.painter.picture(
                self.gpu,
                picture,
                Framing::Contain,
                rect,
                self.scale,
                &mut drawing,
            );
            if front && count > 1 {
                let ring = color(SURFACE);
                for (dx, dy) in [
                    (1.0, 0.0),
                    (-1.0, 0.0),
                    (0.0, 1.0),
                    (0.0, -1.0),
                    (0.7, 0.7),
                    (-0.7, 0.7),
                    (0.7, -0.7),
                    (-0.7, -0.7),
                ] {
                    for sprite in &drawing {
                        let mut halo = sprite.moved(dx * PEEK_RING, dy * PEEK_RING);
                        halo.color = ring;
                        halo.params[2] = 0.0;
                        drawn.sprites.push(halo);
                    }
                }
            }
            let opacity = if front { 1.0 } else { PEEK_BACK };
            drawn
                .sprites
                .extend(drawing.into_iter().map(|sprite| sprite.faded(opacity)));
            drawn.marks.push(Mark {
                key: key.clone(),
                home: Home::Peek,
                rect,
                opacity,
                picture: picture.clone(),
                sprites: (from, drawn.sprites.len()),
            });
        }
    }

    fn overlay(&mut self, part: &Part, x: f32, width: f32, drawn: &mut Drawn) {
        match part {
            Part::Busy(busy) => {
                drawn.busy = Some((
                    *busy,
                    [
                        x + self.hover_inset,
                        0.0,
                        width - 2.0 * self.hover_inset,
                        WIDGET_H,
                    ],
                ));
            }
            Part::Underline {
                width: line,
                height,
                lift,
                opacity,
                color: tint,
            } => {
                drawn.moving = true;
                drawn.sprites.push(
                    Sprite::shape(
                        [
                            x + (width - line) / 2.0,
                            WIDGET_H - lift - height,
                            *line,
                            *height,
                        ],
                        color(*tint),
                        *height,
                        2.0,
                    )
                    .faded(*opacity),
                );
            }
            _ => {}
        }
    }

    fn middle(height: f32) -> f32 {
        (WIDGET_H - height) / 2.0
    }

    fn plain(&mut self, text: &str, size: f32, weight: u16, x: f32, tint: u32, drawn: &mut Drawn) {
        let line = self.line(text, size, weight);
        let top = Self::middle(size * 1.2);
        self.painter.text(
            self.gpu,
            &line,
            (x, top),
            color(tint),
            self.scale,
            &mut drawn.sprites,
        );
    }

    /// Notes a text down among what the widget shows, `width` wide from `x`.
    fn note(
        text: &str,
        (size, weight): (f32, u16),
        (x, width): (f32, f32),
        tint: u32,
        drawn: &mut Drawn,
    ) {
        drawn.pieces.push(Piece {
            rect: [x, Self::middle(size * 1.2), width, size * 1.2],
            ink: Ink::Text {
                text: text.to_owned(),
                size,
                weight,
                color: tint,
                scrolling: None,
            },
        });
    }

    /// As it comes, or turning into it from what it showed before.
    fn morphing(
        &mut self,
        text: &SharedString,
        (size, weight): (f32, u16),
        x: f32,
        tint: u32,
        drawn: &mut Drawn,
    ) {
        let width = self.line(text, size, weight).width;
        Self::note(text, (size, weight), (x, width), tint, drawn);
        let key = drawn.texts.len() as u64;
        let shown = noted(self.before.get(&key), text);
        let from = shown.from.clone();
        drawn.texts.insert(key, shown);
        let Some(from) = from else {
            self.plain(text, size, weight, x, tint, drawn);
            return;
        };
        let line = self.line(text, size, weight);
        let top = Self::middle(size * 1.2);
        let change = self.painter.change(
            self.gpu,
            FONT,
            (from, text),
            (size, weight),
            color(tint),
            ((x, top), 0.0),
            self.scale,
        );
        let mut rest = Vec::new();
        self.painter.text(
            self.gpu,
            &line,
            (x, top),
            color(tint),
            self.scale,
            &mut rest,
        );
        drawn.morphs.push(MorphText {
            rect: [x, 0.0, line.width, WIDGET_H],
            align: 0.0,
            change,
            rest,
            clip: None,
            fade: 1.0,
        });
    }

    fn part(&mut self, part: &Part, x: f32, style: Style, drawn: &mut Drawn) {
        match part {
            Part::Glyph(path, tint) => {
                let rect = [x, Self::middle(GLYPH), GLYPH, GLYPH];
                drawn.pieces.push(Piece {
                    rect,
                    ink: Ink::Glyph {
                        path: path.to_string_lossy().into_owned(),
                        color: *tint,
                    },
                });
                self.painter.glyph_icon(
                    self.gpu,
                    path,
                    rect,
                    color(*tint),
                    self.scale,
                    &mut drawn.sprites,
                );
            }
            Part::Picture(picture, side) => self.painter.picture(
                self.gpu,
                picture,
                Framing::Contain,
                [x, Self::middle(*side), *side, *side],
                self.scale,
                &mut drawn.sprites,
            ),
            Part::Meter { level, color: tint } => {
                let top = Self::middle(METER_H);
                drawn.sprites.push(Sprite::shape(
                    [x, top, METER_W, METER_H],
                    tinted(TINT, TRACK_ALPHA),
                    METER_W,
                    2.0,
                ));
                let level = level.unwrap_or(0.0).clamp(0.0, 1.0);
                if level > 0.0 {
                    let height = (METER_H * level).max(METER_W);
                    drawn.sprites.push(Sprite::shape(
                        [x, top + METER_H - height, METER_W, height],
                        color(*tint),
                        METER_W,
                        2.0,
                    ));
                }
            }
            Part::Text { text, emphasis, .. } => {
                let (size, weight) = Self::text_style(emphasis);
                self.morphing(text, (size, weight), x, style.color, drawn);
            }
            Part::Count(text) => {
                self.morphing(text, (SMALL_SIZE, SEMIBOLD), x, style.color, drawn);
            }
            Part::Plain(text) => {
                self.plain(
                    text,
                    size(style.small),
                    weight(style.small),
                    x,
                    style.color,
                    drawn,
                );
            }
            Part::Marquee { text, slot } => self.marquee(text, *slot, x, style.color, drawn),
            Part::Fixed(part) => self.part(part, x, style, drawn),
            Part::Cluster { color: tint, parts } => {
                let style = Style {
                    color: *tint,
                    ..style
                };
                let mut at = x;
                for part in parts {
                    let width = self.width_of(part, style);
                    self.part(part, at, style, drawn);
                    at += width + ICON_GAP;
                }
            }
            Part::Badged { part, badge, .. } => {
                let width = self.width_of(part, style);
                self.part(part, x, style, drawn);
                if let Some((_, tint)) = badge.as_ref().filter(|(text, _)| text.is_empty()) {
                    let right = x + width + DOT_OVERHANG;
                    let top = Self::middle(GLYPH) - DOT_H / 2.0;
                    drawn.sprites.push(Sprite::shape(
                        [right - DOT_H, top, DOT_H, DOT_H],
                        color(BASE),
                        DOT_H / 2.0,
                        2.0,
                    ));
                    let inset = (DOT_H - DOT_INNER) / 2.0;
                    drawn.sprites.push(Sprite::shape(
                        [right - DOT_H + inset, top + inset, DOT_INNER, DOT_INNER],
                        color(*tint),
                        DOT_INNER / 2.0,
                        2.0,
                    ));
                } else if let Some((text, tint)) = badge {
                    let right = x + width + BADGE_OVERHANG;
                    let top = Self::middle(GLYPH) - BADGE_OVERHANG;
                    drawn.sprites.push(Sprite::shape(
                        [right - BADGE_H, top, BADGE_H, BADGE_H],
                        color(BASE),
                        6.0,
                        2.0,
                    ));
                    drawn.sprites.push(Sprite::shape(
                        [
                            right - BADGE_H + 2.0,
                            top + 2.0,
                            BADGE_H - 4.0,
                            BADGE_H - 4.0,
                        ],
                        color(*tint),
                        4.0,
                        2.0,
                    ));
                    let line = self.line(text, BADGE_TEXT, BOLD);
                    let at = (
                        right - (BADGE_H + line.width) / 2.0,
                        top + (BADGE_H - BADGE_TEXT * 1.2) / 2.0,
                    );
                    self.painter.text(
                        self.gpu,
                        &line,
                        at,
                        color(BASE),
                        self.scale,
                        &mut drawn.sprites,
                    );
                }
            }
            Part::Pill {
                width,
                height,
                color: tint,
            } => drawn.sprites.push(Sprite::shape(
                [x, Self::middle(*height), *width, *height],
                color(*tint),
                *height,
                2.0,
            )),
            Part::Widget(widget) => self.place(widget, x, style, drawn),
            Part::Drawing(drawing) => {
                let key = format!("{}-{}", self.owner, drawn.drawings);
                drawn.drawings += 1;
                self.painter.drawing(
                    self.gpu,
                    &key,
                    drawing,
                    (x, Self::middle(drawing.side)),
                    self.scale,
                    &mut drawn.sprites,
                );
            }
            Part::Peek {
                pictures, swell, ..
            } => self.peek(pictures, *swell, x, drawn),
            Part::Busy(_) | Part::Underline { .. } => {}
        }
    }

    fn marquee(&mut self, text: &str, slot: f32, x: f32, tint: u32, drawn: &mut Drawn) {
        let line = self.line(text, SMALL_SIZE, SEMIBOLD);
        let width = line.width.min(slot);
        Self::note(text, (SMALL_SIZE, SEMIBOLD), (x, width), tint, drawn);
        let top = Self::middle(SMALL_SIZE * 1.2);
        let clip = [x, 0.0, x + slot, WIDGET_H];
        let first = drawn.sprites.len();
        if line.width <= slot {
            self.painter.text(
                self.gpu,
                &line,
                (x, top),
                color(tint),
                self.scale,
                &mut drawn.sprites,
            );
        } else {
            drawn.moving = true;
            let lap = line.width + MARQUEE_GAP;
            let since = self.started.elapsed().as_secs_f32();
            let moved = (since * MARQUEE_SPEED) % lap;
            if let Some(Ink::Text { scrolling, .. }) =
                drawn.pieces.last_mut().map(|piece| &mut piece.ink)
            {
                *scrolling = Some(monotonic_at(Instant::now()).as_secs_f64() - f64::from(since));
            }
            for at in [x - moved, x - moved + lap] {
                self.painter.text(
                    self.gpu,
                    &line,
                    (at, top),
                    color(tint),
                    self.scale,
                    &mut drawn.sprites,
                );
            }
        }
        let scrolling = line.width > slot;
        for sprite in &mut drawn.sprites[first..] {
            if scrolling {
                let at = sprite.rect[0] - x + sprite.rect[2] / 2.0;
                *sprite = sprite.faded(edge_fade(at, slot));
            }
            *sprite = sprite.within(clip);
        }
    }
}

#[cfg(test)]
#[path = "widget_test.rs"]
mod tests;
