//! The password field: a dot for every character, what it says in their place, the lock that
//! opens, or on a login screen the picture of who logs in, and light round its edge while a
//! password is checked.

use std::{
    f32::consts::PI,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use super::{
    entry::{Entry, Phase},
    glass_box::{self, POWER},
    pen::{Anchor, Pen, Spot, paint},
};
use crate::{
    glyphs::bundled,
    gpu::{Framing, Sprite},
    picture::Picture,
    spring::{Spring, SpringConfig},
    stage::{CONTENT_IN, CONTENT_OUT, FOLD_SPRING, SHAPE_SPRING},
    theme::{BLUE, RED, TEXT, YELLOW},
};

/// Its size on a screen 900 tall.
pub const WIDTH: f32 = 336.0;
pub const HEIGHT: f32 = 54.0;
pub const RADIUS: f32 = 16.0;

const KNOCK: SpringConfig = SpringConfig::new(420.0, 15.0, 1.0);
/// How hard a wrong password knocks the field aside.
const KNOCKED: f32 = 520.0;
pub(super) const DOT: f32 = 9.0;
pub(super) const DOT_GAP: f32 = 18.0;
/// How a dot comes, from how big, and how the others make room.
const DOT_FROM: f32 = 0.4;
const DOT_GROWS: SpringConfig = SpringConfig::new(260.0, 32.2, 1.0);
const DOT_SHIFTS: SpringConfig = SpringConfig::new(190.0, 27.6, 1.0);
/// Room either side of the dots.
const DOT_ROOM: f32 = 130.0;
pub(super) const ICON: f32 = 20.0;
pub(super) const ICON_INSET: f32 = 17.0;
/// The picture of who logs in, in the lock's place.
const FACE: f32 = 28.0;
/// Kept clear either side of what it says.
pub(super) const SAYS_ROOM: f32 = ICON_INSET + ICON + 8.0;
const WIDEST: f32 = 760.0;
const EDGE: f32 = 2.0;
const SAYS_AFTER: Duration = Duration::from_millis(60);
const SAYS_DRIFT: f32 = 8.0;
/// Turns a second of the light round the edge.
const TURNS: f32 = 300.0 / 360.0;

/// How wide it is to say `text`, on a screen `k` times the size it is meant for: wider than usual
/// for a reason that would not fit.
pub fn width_for(text: Option<&str>, k: f32, pen: &mut Pen<'_>) -> f32 {
    let needed = text.map_or(0.0, |text| {
        pen.width(text, 16.0 * k, 400) + 2.0 * SAYS_ROOM * k
    });
    needed.ceil().clamp(WIDTH * k, WIDEST * k)
}

struct Dot {
    x: Spring,
    size: Spring,
    red: bool,
    gone: bool,
}

struct Says {
    text: String,
    red: bool,
    shown: Spring,
}

struct Icons {
    lock: Option<PathBuf>,
    open: Option<PathBuf>,
    caps: Option<PathBuf>,
}

pub struct Field {
    dots: Vec<Dot>,
    says: Vec<Says>,
    busy: Spring,
    refused: Spring,
    warned: Spring,
    caps: Spring,
    open: Spring,
    grace: Spring,
    shake: Spring,
    tries: u32,
    phase: Phase,
    started: Instant,
    icons: Icons,
    /// Shown in place of the lock, on a login screen.
    pub face: Option<PathBuf>,
}

/// Springs from 0 to 1.
fn share() -> Spring {
    Spring::new(0.0, SHAPE_SPRING, 0.002)
}

fn send(spring: &mut Spring, on: bool, config: SpringConfig) {
    let target = f32::from(u8::from(on));
    if spring.target() != target {
        spring.retarget(target, config);
    }
}

impl Field {
    pub fn new(now: Instant) -> Self {
        Self {
            dots: Vec::new(),
            says: Vec::new(),
            busy: share(),
            refused: share(),
            warned: share(),
            caps: share(),
            open: share(),
            grace: share(),
            shake: Spring::new(0.0, KNOCK, 0.05),
            tries: 0,
            phase: Phase::Locked,
            started: now,
            icons: Icons {
                lock: bundled("lock"),
                open: bundled("lock-open"),
                caps: bundled("arrow-big-up-dash"),
            },
            face: None,
        }
    }

    fn live(&self) -> usize {
        self.dots.iter().filter(|dot| !dot.gone).count()
    }

    /// Takes away the last `count` dots.
    fn take(&mut self, count: usize, red: bool) {
        let live = self.dots.iter_mut().rev().filter(|dot| !dot.gone);
        for dot in live.take(count) {
            dot.gone = true;
            dot.red = red;
            dot.size
                .retarget(0.0, if red { CONTENT_IN } else { CONTENT_OUT });
        }
    }

    fn space(&mut self) {
        let count = self.live();
        let gap = DOT_GAP.min((WIDTH - DOT_ROOM) / count.max(1) as f32);
        let live = self.dots.iter_mut().filter(|dot| !dot.gone);
        for (index, dot) in live.enumerate() {
            let x = (index as f32 - (count as f32 - 1.0) / 2.0) * gap;
            if dot.x.target().is_nan() {
                dot.x.reset(x);
            }
            dot.x.retarget(x, DOT_SHIFTS);
        }
    }

    /// Follows `entry`.
    pub fn aim(&mut self, entry: &Entry, now: Instant) {
        let phase = entry.phase;
        if entry.tries != self.tries {
            self.tries = entry.tries;
            self.shake.kick(KNOCKED);
            self.take(usize::MAX, true);
        }
        if matches!(phase, Phase::Leaving | Phase::Open) {
            if !matches!(self.phase, Phase::Leaving | Phase::Open) {
                for dot in self.dots.iter_mut().filter(|dot| !dot.gone) {
                    dot.gone = true;
                    dot.x
                        .retarget(-WIDTH / 2.0 + ICON_INSET + ICON / 2.0, SHAPE_SPRING);
                    dot.size.retarget(0.0, FOLD_SPRING);
                }
            }
        } else {
            let live = self.live();
            if live > entry.count() {
                self.take(live - entry.count(), false);
                self.space();
            } else if live < entry.count() {
                for _ in live..entry.count() {
                    let mut size = Spring::new(DOT_FROM, DOT_GROWS, 0.005);
                    size.retarget(1.0, DOT_GROWS);
                    self.dots.push(Dot {
                        x: Spring::new(f32::NAN, SHAPE_SPRING, 0.05),
                        size,
                        red: false,
                        gone: false,
                    });
                }
                self.space();
            }
        }
        self.phase = phase;
        send(&mut self.busy, phase == Phase::Checking, SHAPE_SPRING);
        send(&mut self.refused, phase == Phase::Refused, CONTENT_IN);
        let warns = entry.caps && phase == Phase::Locked;
        send(&mut self.warned, warns, CONTENT_IN);
        send(&mut self.caps, entry.caps && entry.on(), CONTENT_IN);
        let opens = matches!(phase, Phase::Leaving | Phase::Open);
        send(&mut self.open, opens, SHAPE_SPRING);
        send(&mut self.grace, entry.grace(now).is_some(), CONTENT_IN);
        let text = entry.says(now);
        let last = self
            .says
            .iter_mut()
            .rfind(|says| says.shown.target() == 1.0);
        if last.as_ref().map(|says| &says.text) != text.as_ref() {
            if let Some(last) = last {
                last.shown.retarget(0.0, CONTENT_OUT);
            }
            if let Some(text) = text {
                let mut shown = Spring::new(0.0, CONTENT_IN, 0.002);
                shown.retarget_at(1.0, CONTENT_IN, now + SAYS_AFTER);
                self.says.push(Says {
                    text,
                    red: phase == Phase::Refused,
                    shown,
                });
            }
        }
    }

    fn springs(&mut self) -> [&mut Spring; 7] {
        [
            &mut self.busy,
            &mut self.refused,
            &mut self.warned,
            &mut self.caps,
            &mut self.open,
            &mut self.grace,
            &mut self.shake,
        ]
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        for spring in self.springs() {
            spring.advance(dt, now);
        }
        for dot in &mut self.dots {
            dot.x.advance(dt, now);
            dot.size.advance(dt, now);
        }
        self.dots
            .retain(|dot| !dot.gone || dot.size.value() >= 0.01);
        for says in &mut self.says {
            says.shown.advance(dt, now);
        }
        self.says
            .retain(|says| says.shown.target() > 0.0 || says.shown.value() >= 0.01);
    }

    pub fn is_settled(&mut self) -> bool {
        self.busy.value() < 0.002
            && self.grace.value() < 0.002
            && self.springs().iter().all(|spring| spring.is_settled())
            && self
                .dots
                .iter()
                .all(|dot| dot.x.is_settled() && dot.size.is_settled())
            && self.says.iter().all(|says| says.shown.is_settled())
    }

    /// Where it is round `centre`, `size` big, and how round its corners are.
    pub fn shape(&self, centre: (f32, f32), size: (f32, f32), k: f32) -> ([f32; 4], f32) {
        let (w, h) = size;
        let left = centre.0 + self.shake.value() * k - w / 2.0;
        let radius = (RADIUS * k).min(h / 2.0).min(w / 2.0);
        ([left, centre.1 - h / 2.0, w, h], radius)
    }

    /// Draws it round `centre`, `size` big, `shown` of it there and `words` of what is in it.
    /// `grace` is how much of the time to take the lock back is left, and `hover` the glass the
    /// pointer lights on it.
    pub fn draw(
        &self,
        centre: (f32, f32),
        size: (f32, f32),
        (shown, words, grace): (f32, f32, f32),
        (k, now): (f32, Instant),
        hover: Option<Sprite>,
        pen: &mut Pen<'_>,
    ) {
        if shown < 0.004 {
            return;
        }
        let (w, h) = size;
        let (cx, cy) = (centre.0 + self.shake.value() * k, centre.1);
        let (rect, radius) = self.shape(centre, size, k);
        glass_box::draw(rect, radius, shown, k, pen.out);
        pen.out.extend(hover);
        let edge = EDGE * k;
        let busy = self.busy.value().clamp(0.0, 1.0);
        if busy > 0.002 {
            let phase = (now.duration_since(self.started).as_secs_f32() * TURNS).fract();
            pen.out.push(Sprite::sweep(
                rect,
                (radius, POWER),
                edge,
                phase,
                busy * shown,
            ));
        }
        for (spring, tint, strength) in [(&self.refused, RED, 0.9), (&self.warned, YELLOW, 0.7)] {
            let lit = spring.value().clamp(0.0, 1.0) * strength * shown;
            if lit > 0.002 {
                pen.out
                    .push(Sprite::ring(rect, paint(tint, lit), radius, POWER).lined(edge));
            }
        }
        let shown = shown * words;
        for says in &self.says {
            let come = says.shown.value();
            let from = if says.shown.target() > 0.0 {
                SAYS_DRIFT
            } else {
                -SAYS_DRIFT
            };
            let tint = if says.red { RED } else { TEXT };
            let spot = Spot {
                still: says.shown.is_settled() && self.shake.is_settled(),
                ..Spot::still((cx, cy + (1.0 - come) * from * k))
            };
            let room = w - 2.0 * SAYS_ROOM * k + 1.0;
            let text = pen.shortened(&says.text, (16.0 * k, 400), room);
            pen.text(
                &text,
                (16.0 * k, 400.0),
                Anchor::Centre,
                spot,
                paint(tint, come.clamp(0.0, 1.0) * shown),
            );
        }
        for dot in &self.dots {
            let side = DOT * k * dot.size.value().max(0.0);
            let x = cx + dot.x.value() * k;
            let tint = if dot.red { RED } else { 0x00ff_ffff };
            pen.out.push(Sprite::shape(
                [x - side / 2.0, cy - side / 2.0, side, side],
                paint(tint, shown),
                side / 2.0,
                2.0,
            ));
        }
        let icon = |x: f32, by: f32| Spot {
            by,
            still: by == 1.0 && self.shake.is_settled(),
            ..Spot::still((x, cy))
        };
        let open = self.open.value().clamp(0.0, 1.0);
        let swell = if self.open.is_settled() {
            1.0
        } else {
            1.0 + 0.12 * (open * PI).sin()
        };
        let left = cx - w / 2.0 + (ICON_INSET + ICON / 2.0) * k;
        if let Some(face) = &self.face {
            draw_face(face, (left, cy), shown, k, pen);
        } else {
            for (path, part) in [(&self.icons.lock, 1.0 - open), (&self.icons.open, open)] {
                if let Some(path) = path {
                    pen.glyph(path, ICON * k, icon(left, swell), paint(TEXT, part * shown));
                }
            }
        }
        let caps = self.caps.value().clamp(0.0, 1.0);
        if let Some(path) = &self.icons.caps {
            let right = cx + w / 2.0 - (ICON_INSET + ICON / 2.0) * k;
            pen.glyph(
                path,
                ICON * k,
                icon(right, 1.0),
                paint(YELLOW, caps * shown),
            );
        }
        let draining = self.grace.value().clamp(0.0, 1.0) * shown;
        if draining > 0.002 && grace > 0.0 {
            let wide = (w - 48.0 * k).max(0.0) * grace.clamp(0.0, 1.0);
            pen.out.push(Sprite::shape(
                [cx - wide / 2.0, cy + h / 2.0 - 7.0 * k, wide, 2.0 * k],
                paint(BLUE, draining),
                k,
                2.0,
            ));
        }
    }
}

/// `path` as a round picture round `at`, `shown` of it there.
fn draw_face(path: &Path, at: (f32, f32), shown: f32, k: f32, pen: &mut Pen<'_>) {
    let side = (FACE * k * pen.scale).round() / pen.scale;
    let first = pen.out.len();
    pen.painter.picture(
        pen.gpu,
        &Picture::File(path.to_path_buf()),
        Framing::Cover,
        [-side / 2.0, -side / 2.0, side, side],
        pen.scale,
        pen.out,
    );
    if pen.out.len() == first {
        return;
    }
    for sprite in &mut pen.out[first..] {
        *sprite = sprite.rounded(side / 2.0).faded(shown).moved(at.0, at.1);
    }
    let rim = [at.0 - side / 2.0, at.1 - side / 2.0, side, side];
    pen.out
        .push(Sprite::ring(rim, paint(TEXT, 0.25 * shown), side / 2.0, 2.0).lined(k));
}
