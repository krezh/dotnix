//! The login screen's session picker: island's dropdown at the lock's size. A chip of raised glass
//! showing the session picked grows into the list of them as one shape, its label fading before the
//! rows come in, and folds back into it. It sits at the foot of the screen, so it grows up, keeping
//! its foot, and evenly to both sides as far as the screen lets it.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use super::{
    ground::Ground,
    item::send,
    pen::{Anchor, Pen, Spot, paint},
};
use crate::{
    components::popover::{cover, opener_shown, rows_shown},
    glyphs::bundled,
    gpu::{
        Sprite,
        glass::{Glass, Tone},
        inside,
    },
    math::{color, mix},
    spring::Spring,
    stage::{CONTENT_IN, CONTENT_OUT, SHAPE_SPRING},
    theme::{
        CARD_SHADOW_ALPHA, CARD_SHADOW_DROP, CARD_SHADOW_SIGMA, CRUST, RAISED_SHADOW_ALPHA,
        RAISED_SHADOW_DROP, RAISED_SHADOW_SIGMA, RAISED_UNDER_ALPHA, SHEET_OPACITY,
        SHEET_SHADOW_ALPHA, SHEET_SHADOW_DROP, SHEET_SHADOW_SIGMA, SUBTEXT1, SURFACE, TEXT, TINT,
    },
};

/// Where its chip starts and the middle of it, on a screen 1600 by 900.
pub const AT: (f32, f32) = (44.0, 852.0);
/// The panel's dropdown is this much smaller, as the lock's icons are than a panel's.
pub const CHIP_H: f32 = 32.0;
const CHIP_RADIUS: f32 = 8.0;
const CHIP_PAD: f32 = 11.0;
const CHIP_GAP: f32 = 5.0;
const CHIP_TEXT: f32 = 16.0;
const CHEVRON: f32 = 16.0;
const LIST_RADIUS: f32 = 13.0;
const LIST_PAD: f32 = 5.0;
const ROW_H: f32 = 40.0;
const ROW_GAP: f32 = 3.0;
const ROW_RADIUS: f32 = 11.0;
const ROW_PAD: f32 = 11.0;
/// Between a row's name and its tick.
const ROW_SPACE: f32 = 10.0;
const ROW_TEXT: f32 = 17.0;
const CHECK: f32 = 19.0;
const WEIGHT: u16 = 600;
/// Kept clear of the screen's edge as it grows.
const MARGIN: f32 = 16.0;
/// The glass on the chip, and the list the pointer's glass slides along.
const CHIP_KEY: usize = usize::MAX;
const LIST_KEY: usize = usize::MAX - 1;

pub struct Pick {
    names: Vec<String>,
    chosen: Arc<AtomicUsize>,
    pub open: bool,
    /// From the chip, at 0, to the list, at 1.
    grow: Spring,
    shown: Spring,
    glass: Glass<usize>,
    pointer: Option<(f32, f32)>,
    held: bool,
    /// The session picked stays as it is, while the password is being checked.
    fixed: bool,
    chevron: Option<PathBuf>,
    check: Option<PathBuf>,
    /// Where the chip and each row were last drawn, for the pointer.
    chip: [f32; 4],
    list: [f32; 4],
    rows: Vec<[f32; 4]>,
}

impl Pick {
    pub fn new(names: Vec<String>, chosen: Arc<AtomicUsize>) -> Self {
        Self {
            names,
            chosen,
            open: false,
            grow: Spring::new(0.0, SHAPE_SPRING, 0.001),
            shown: Spring::new(0.0, CONTENT_IN, 0.002),
            glass: Glass::default(),
            pointer: None,
            held: false,
            fixed: false,
            chevron: bundled("chevron-down"),
            check: bundled("check"),
            chip: [0.0; 4],
            list: [0.0; 4],
            rows: Vec::new(),
        }
    }

    fn chosen(&self) -> usize {
        self.chosen
            .load(Ordering::Relaxed)
            .min(self.names.len().saturating_sub(1))
    }

    /// Shows it or not, as the rest of what is on the glass comes and goes; it comes after `hold`.
    pub fn show(&mut self, on: bool, hold: Duration, now: Instant) {
        if on {
            send(&mut self.shown, 1.0, CONTENT_IN, hold, now);
        } else {
            send(&mut self.shown, 0.0, CONTENT_OUT, Duration::ZERO, now);
        }
        if !on {
            self.close();
        }
    }

    pub fn close(&mut self) {
        self.aim(false);
    }

    /// Its list open as if drawn, with the pointer on the first row.
    #[cfg(test)]
    pub fn open_on_first_row(&mut self) {
        self.shown = Spring::new(1.0, CONTENT_IN, 0.002);
        self.grow = Spring::new(1.0, SHAPE_SPRING, 0.001);
        self.open = true;
        let rows = self.names.len();
        self.rows = (0..rows)
            .map(|row| [0.0, row as f32 * 45.0, 100.0, 40.0])
            .collect();
        self.list = [0.0, 0.0, 100.0, rows as f32 * 45.0];
        self.pointer = Some((50.0, 20.0));
    }

    /// Keeps the session picked as it is, closed, or lets it be picked again.
    pub fn fix(&mut self, fixed: bool) {
        self.fixed = fixed;
        if fixed {
            self.close();
        }
    }

    fn aim(&mut self, open: bool) {
        self.open = open;
        let target = f32::from(u8::from(open));
        if self.grow.target() != target {
            self.grow.retarget(target, SHAPE_SPRING);
        }
    }

    pub fn advance(&mut self, dt: f32, now: Instant) {
        self.grow.advance(dt, now);
        self.shown.advance(dt, now);
        self.glass.advance(dt, now);
    }

    pub fn is_settled(&self) -> bool {
        self.grow.is_settled() && self.shown.is_settled() && self.glass.is_settled()
    }

    fn live(&self) -> bool {
        !self.fixed && self.shown.target() > 0.0 && self.shown.value() > 0.5
    }

    /// Whether the pointer is on it.
    pub fn is_over(&self) -> bool {
        let rect = if self.open { self.list } else { self.chip };
        self.live() && self.pointer.is_some_and(|at| inside(rect, at))
    }

    /// Follows the pointer; whether that changes how it looks.
    pub fn point(&mut self, pointer: Option<(f32, f32)>) -> bool {
        let was = self.is_over();
        self.pointer = pointer;
        was || self.is_over()
    }

    /// A press went down; whether it is this one's, as every press is while it is open.
    pub fn press(&mut self) -> bool {
        self.held = self.is_over();
        self.held || self.open
    }

    /// The press came up; whether this took it. A row picks its session; anywhere else but the
    /// list closes it.
    pub fn release(&mut self) -> bool {
        let held = std::mem::take(&mut self.held);
        if !self.live() {
            return false;
        }
        if !self.open {
            let opens = held && self.is_over();
            if opens {
                self.aim(true);
            }
            return opens;
        }
        let row = self.pointer.and_then(|at| {
            let ready = rows_shown(self.grow.value()) >= 1.0;
            ready
                .then(|| self.rows.iter().position(|row| inside(*row, at)))
                .flatten()
        });
        if let Some(row) = row {
            self.chosen.store(row, Ordering::Relaxed);
            self.close();
        } else if !self.is_over() {
            self.close();
        }
        true
    }

    pub fn draw(&mut self, shown: f32, ground: &Ground, pen: &mut Pen<'_>) {
        let shown = shown * self.shown.value().clamp(0.0, 1.0);
        self.glass.begin(self.pointer);
        if shown < 0.004 || self.names.is_empty() {
            self.glass.finish();
            return;
        }
        let k = ground.k;
        let chosen = self.chosen();
        let label = self.names[chosen].clone();
        let chip_w =
            (2.0 * CHIP_PAD + CHIP_GAP + CHEVRON) * k + pen.width(&label, CHIP_TEXT * k, WEIGHT);
        let chip_h = CHIP_H * k;
        let (left, middle) = ground.bottom_left(AT.0, AT.1);
        let foot = middle + chip_h / 2.0;
        self.chip = [left, foot - chip_h, chip_w, chip_h];
        let widest = self
            .names
            .iter()
            .map(|name| pen.width(name, ROW_TEXT * k, WEIGHT))
            .fold(0.0, f32::max);
        let count = self.names.len() as f32;
        let open_w =
            (widest + (2.0 * ROW_PAD + ROW_SPACE + CHECK + 2.0 * LIST_PAD) * k).max(chip_w);
        let open_h = (count * ROW_H + (count - 1.0) * ROW_GAP + 2.0 * LIST_PAD) * k;
        let chip_mid = left + chip_w / 2.0;
        let open_x = (chip_mid - open_w / 2.0).max(MARGIN * k);
        let pushed = open_x - (chip_mid - open_w / 2.0);
        self.list = [open_x, foot - open_h, open_w, open_h];

        let grown = self.grow.value();
        let look = grown.clamp(0.0, 1.0);
        let w = mix(chip_w, open_w, grown).max(0.0);
        let h = mix(chip_h, open_h, grown).max(0.0).round();
        let x = (chip_mid - w / 2.0 + pushed * look).round();
        let rect = [x, foot - h, w, h];
        let radius = mix(CHIP_RADIUS, LIST_RADIUS, look) * k;
        let shown_cover = cover(look);
        let resting = 1.0 - shown_cover;
        let shade =
            |tint: u32, alpha: u8, by: f32| paint(tint, f32::from(alpha) / 255.0 * by * shown);
        let out = &mut *pen.out;
        out.push(Sprite::drop_shadow(
            rect,
            shade(CRUST, RAISED_SHADOW_ALPHA, resting),
            radius,
            RAISED_SHADOW_SIGMA * k,
            RAISED_SHADOW_DROP * k,
        ));
        out.push(Sprite::drop_shadow(
            rect,
            shade(CRUST, CARD_SHADOW_ALPHA, shown_cover),
            radius,
            CARD_SHADOW_SIGMA * k,
            CARD_SHADOW_DROP * k,
        ));
        out.push(Sprite::drop_shadow(
            rect,
            shade(CRUST, SHEET_SHADOW_ALPHA, shown_cover),
            radius,
            SHEET_SHADOW_SIGMA * k,
            SHEET_SHADOW_DROP * k,
        ));
        out.push(Sprite::shape(
            rect,
            paint(SURFACE, SHEET_OPACITY * shown_cover * shown),
            radius,
            2.0,
        ));
        out.push(Sprite::shape(
            rect,
            shade(CRUST, RAISED_UNDER_ALPHA, resting),
            radius,
            2.0,
        ));
        out.push(
            Sprite::shape(rect, [0.0; 4], radius, 2.0)
                .carded(color(TINT).map(|channel| channel * shown), true)
                .grown(look),
        );
        let chip_over = !self.open && self.is_over();
        let bare = Sprite::shape(self.chip, [0.0; 4], CHIP_RADIUS * k, 2.0);
        if let Some(lit) = self.glass.lit(CHIP_KEY, None, bare, chip_over, self.held) {
            out.push(lit.faded(shown * opener_shown(look)));
        }

        let opener = opener_shown(look) * shown;
        if opener > 0.002 {
            let y = rect[1] + rect[3] / 2.0;
            let text_x = rect[0] + CHIP_PAD * k;
            let words = paint(SUBTEXT1, opener);
            pen.text(
                &label,
                (CHIP_TEXT * k, f32::from(WEIGHT)),
                Anchor::Left,
                Spot::still((text_x, y)),
                words,
            );
            if let Some(chevron) = &self.chevron {
                let chevron_x = rect[0] + rect[2] - (CHIP_PAD + CHEVRON / 2.0) * k;
                pen.glyph(chevron, CHEVRON * k, Spot::still((chevron_x, y)), words);
            }
        }

        let rows = rows_shown(look) * shown;
        let along = rect[0] + rect[2] / 2.0 - (open_x + open_w / 2.0);
        let bounds = [rect[0], rect[1], rect[0] + rect[2], rect[1] + rect[3]];
        self.rows.clear();
        for (index, name) in self.names.iter().enumerate() {
            let top = self.list[1] + (LIST_PAD + index as f32 * (ROW_H + ROW_GAP)) * k;
            let row = [
                open_x + LIST_PAD * k + along,
                top,
                open_w - 2.0 * LIST_PAD * k,
                ROW_H * k,
            ];
            self.rows.push(row);
            if rows < 0.002 {
                continue;
            }
            let shape = Sprite::shape(row, [0.0; 4], ROW_RADIUS * k, 2.0);
            let current = index == chosen;
            let first = pen.out.len();
            if current {
                let glazed = self.glass.glazed(index, shape, self.held, Tone::Chosen);
                pen.out.push(glazed);
            }
            let over = self.open && self.pointer.is_some_and(|at| inside(row, at));
            if let Some(lit) = self
                .glass
                .lit(index, Some(LIST_KEY), shape, over, self.held)
            {
                pen.out.push(lit);
            }
            let y = row[1] + row[3] / 2.0;
            let tint = if current { TEXT } else { SUBTEXT1 };
            let words = paint(tint, 1.0);
            let spot = Spot::still((row[0] + ROW_PAD * k, y));
            pen.text(
                name,
                (ROW_TEXT * k, f32::from(WEIGHT)),
                Anchor::Left,
                spot,
                words,
            );
            if current && let Some(check) = &self.check {
                let check_x = row[0] + row[2] - (ROW_PAD + CHECK / 2.0) * k;
                pen.glyph(
                    check,
                    CHECK * k,
                    Spot::still((check_x, y)),
                    paint(TEXT, 1.0),
                );
            }
            for sprite in &mut pen.out[first..] {
                *sprite = sprite.faded(rows).within(bounds);
            }
        }
        self.glass.finish();
    }
}

#[cfg(test)]
#[path = "pick_test.rs"]
mod tests;
