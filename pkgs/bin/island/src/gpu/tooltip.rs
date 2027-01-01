//! Lays a [`Tooltip`] out into sprites, centered under the pointer (above it when there is no room
//! below) and kept on the surface, long text wrapped rather than cut. Every tooltip is the same
//! columns: labels, the bar, values, and figures at the right edge.

use std::{path::PathBuf, rc::Rc};

use super::{
    node::{MEDIUM, SEMIBOLD},
    paint::{Fit, Line, Painter},
    renderer::{Gpu, Sprite},
    widget::tinted,
};
use crate::{
    components::popover::SHADOW_SPREAD,
    math::color,
    stage::{SURFACE_H, SURFACE_W},
    theme::{
        FONT, OVERLAY2, SHADOW_ALPHA, SUBTEXT0, SURFACE, SURFACE_BORDER_ALPHA, SURFACE1, TEXT,
    },
    tooltip::{Figure, Group, Pill, Row, Tooltip},
    ui::SMALL_SIZE,
};

const GAP: f32 = 24.0;
/// Above the pointer, when there is no room below.
const ABOVE_GAP: f32 = 8.0;
/// The widest its content grows before text wraps.
const MOST_W: f32 = 480.0;
const EDGE: f32 = 4.0;
const PAD: (f32, f32) = (12.0, 7.0);
const RADIUS: f32 = 10.0;
/// A line of text, and between two rows, and two rows of different groups.
const LINE_H: f32 = 20.0;
const ROW_GAP: f32 = 2.0;
const APART_GAP: f32 = 8.0;
const RULE_GAP: f32 = 5.0;
const RULE_ALPHA: u8 = 0x99;
/// Either side of the bar.
const COLUMN_GAP: f32 = 9.0;
const BAR_W: f32 = 2.0;
/// The bar stops this short of its row's top and foot.
const BAR_INSET: f32 = 1.0;
const GLYPH: f32 = 15.0;
/// Between the glyph, the name, its note and the pills.
const HEAD_GAP: f32 = 7.0;
/// The least between the heading's words and its pills.
const PILLS_GAP: f32 = 25.0;
/// The least between a value and its figure.
const FIGURE_GAP: f32 = 18.0;
/// The least room words keep beside a figure, and the most a label takes of it all.
const LEAST_W: f32 = 80.0;
const LABEL_SHARE: f32 = 0.5;
const TAG_SIZE: f32 = 11.0;
const TAG_H: f32 = 16.0;
const TAG_PAD: f32 = 6.0;
const TAG_ALPHA: u8 = 0x33;
/// A meter's value keeps this much room, so the tracks line up.
const METER_VALUE_W: f32 = 30.0;
const TRACK_W: f32 = 96.0;
const TRACK_H: f32 = 4.0;

/// Something placed from the top left of the tooltip's content.
enum Mark {
    Icon(PathBuf, [f32; 4], u32),
    Text(Rc<Line>, (f32, f32), u32),
    Shape([f32; 4], [f32; 4], f32),
    /// A line across the whole tooltip, this far down.
    Rule(f32),
}

/// Something ending this far short of the right edge, placed once the width is known.
struct Ending {
    line: Rc<Line>,
    short: f32,
    top: f32,
    color: u32,
    pill: bool,
}

pub fn sprites(
    painter: &mut Painter,
    gpu: &Gpu,
    tooltip: &Tooltip,
    pointer: (f32, f32),
    scale: f32,
    out: &mut Vec<Sprite>,
) {
    let (marks, width, height) = Layout::new(painter, scale).of(tooltip);
    let (w, h) = (width + 2.0 * PAD.0, height + 2.0 * PAD.1);
    let x = (pointer.0 - w / 2.0).min(SURFACE_W - w - EDGE).max(EDGE);
    let below = pointer.1 + GAP;
    let y = if below + h <= SURFACE_H - EDGE {
        below
    } else {
        (pointer.1 - ABOVE_GAP - h).max(EDGE)
    };
    let rect = [x.round(), y.round(), w, h];
    out.push(Sprite::shadow(
        [
            rect[0] - SHADOW_SPREAD,
            rect[1] - SHADOW_SPREAD,
            w + 2.0 * SHADOW_SPREAD,
            h + 2.0 * SHADOW_SPREAD,
        ],
        [0.0, 0.0, 0.0, SHADOW_ALPHA],
        RADIUS,
        SHADOW_SPREAD,
        0.0,
    ));
    out.push(Sprite::shape(
        rect,
        color(SURFACE).map(|channel| channel * 0.97),
        RADIUS,
        2.0,
    ));
    out.push(Sprite::ring(
        rect,
        tinted(SURFACE1, SURFACE_BORDER_ALPHA),
        RADIUS,
        2.0,
    ));
    let (left, top) = (rect[0] + PAD.0, rect[1] + PAD.1);
    for mark in marks {
        match mark {
            Mark::Icon(path, [x, y, w, h], tint) => painter.glyph_icon(
                gpu,
                &path,
                [left + x, top + y, w, h],
                color(tint),
                scale,
                out,
            ),
            Mark::Text(line, (x, y), tint) => {
                painter.text(gpu, &line, (left + x, top + y), color(tint), scale, out);
            }
            Mark::Shape([x, y, w, h], fill, radius) => {
                out.push(Sprite::shape([left + x, top + y, w, h], fill, radius, 2.0));
            }
            Mark::Rule(y) => out.push(Sprite::shape(
                [rect[0], top + y, w, 1.0],
                tinted(SURFACE1, RULE_ALPHA),
                0.0,
                2.0,
            )),
        }
    }
}

/// Where text of `size` starts down a line `height` high, so it sits in its middle.
fn centered(height: f32, size: f32) -> f32 {
    (height - size * 1.2) / 2.0
}

/// How wide its content may grow before text wraps.
fn room() -> f32 {
    MOST_W.min(SURFACE_W - 2.0 * (EDGE + PAD.0))
}

fn strength(group: &Group) -> u16 {
    if group.single() { SEMIBOLD } else { MEDIUM }
}

/// How far in a group's labels start, past the glyph that leads a single row.
fn indent(group: &Group) -> f32 {
    if group.single() && group.mark().is_some() {
        GLYPH + HEAD_GAP
    } else {
        0.0
    }
}

struct Layout<'a> {
    painter: &'a mut Painter,
    scale: f32,
    marks: Vec<Mark>,
    endings: Vec<Ending>,
    width: f32,
    y: f32,
}

impl<'a> Layout<'a> {
    fn new(painter: &'a mut Painter, scale: f32) -> Self {
        Self {
            painter,
            scale,
            marks: Vec::new(),
            endings: Vec::new(),
            width: 0.0,
            y: 0.0,
        }
    }

    fn of(mut self, tooltip: &Tooltip) -> (Vec<Mark>, f32, f32) {
        let groups = tooltip.groups();
        let rows = || groups.iter().flat_map(Group::rows);
        let labels = self.label_width(groups);
        let values = rows()
            .filter(|row| row.percent().is_some())
            .map(|row| self.line(row.value(), SEMIBOLD).width.ceil())
            .fold(METER_VALUE_W, f32::max);
        // What is metered sits right under its name, so the rules only part one from the next.
        let ruled = groups.len() == 1 && rows().all(|row| row.percent().is_none());
        for (index, group) in groups.iter().enumerate() {
            if index > 0 {
                self.rule();
            }
            if !group.name().is_empty() {
                self.heading(group);
                if !group.rows().is_empty() {
                    if ruled {
                        self.rule();
                    } else {
                        self.y += ROW_GAP;
                    }
                }
            }
            for (index, row) in group.rows().iter().enumerate() {
                if index > 0 {
                    self.y += if row.is_apart() { APART_GAP } else { ROW_GAP };
                }
                self.row(group, row, labels, values);
            }
        }
        self.finish()
    }

    fn line(&mut self, text: &str, weight: u16) -> Rc<Line> {
        self.painter.line(text, SMALL_SIZE, weight, self.scale)
    }

    /// The column every group's labels share.
    fn label_width(&mut self, groups: &[Group]) -> f32 {
        let mut widest: f32 = 0.0;
        for group in groups {
            for row in group.rows() {
                let line = self.line(row.label(), strength(group));
                widest = widest.max(indent(group) + line.width.ceil());
            }
        }
        widest.min(room() * LABEL_SHARE)
    }

    fn rule(&mut self) {
        self.marks.push(Mark::Rule(self.y + RULE_GAP));
        self.y += 2.0 * RULE_GAP + 1.0;
    }

    /// `text` from `x` at the current height, none of it cut; how many lines it took and how far
    /// the first and the widest reach.
    fn words(
        &mut self,
        text: &str,
        (x, y): (f32, f32),
        (weight, tint): (u16, u32),
        room: f32,
    ) -> (f32, f32, f32) {
        let fit = Fit {
            room: Some(room.max(LEAST_W)),
            wraps: true,
            ellipsis: false,
            most: None,
        };
        let lines = self
            .painter
            .fitted(FONT, text, (SMALL_SIZE, weight), fit, self.scale);
        let count = lines.len().max(1) as f32;
        let first = lines.first().map_or(0.0, |line| line.width);
        let mut widest: f32 = 0.0;
        for (index, line) in lines.into_iter().enumerate() {
            widest = widest.max(line.width);
            let top = y + index as f32 * LINE_H + centered(LINE_H, SMALL_SIZE);
            self.marks.push(Mark::Text(line, (x, top), tint));
        }
        (count, first, widest)
    }

    fn glyph(&mut self, group: &Group) -> f32 {
        let Some((path, tint)) = group.mark() else {
            return 0.0;
        };
        let top = self.y + ((LINE_H - GLYPH) / 2.0).round();
        self.marks.push(Mark::Icon(
            path.to_path_buf(),
            [0.0, top, GLYPH, GLYPH],
            tint,
        ));
        GLYPH + HEAD_GAP
    }

    /// Puts `pill` `short` of the right edge; how much it takes.
    fn pill(&mut self, pill: &Pill, short: f32) -> f32 {
        let line = self.painter.line(&pill.text, TAG_SIZE, MEDIUM, self.scale);
        let width = line.width.ceil() + 2.0 * TAG_PAD;
        self.endings.push(Ending {
            line,
            short,
            top: self.y,
            color: pill.color,
            pill: true,
        });
        width
    }

    fn heading(&mut self, group: &Group) {
        let start = self.glyph(group);
        let mut pills = 0.0;
        for pill in group.pills().iter().rev() {
            if pills > 0.0 {
                pills += HEAD_GAP;
            }
            pills += self.pill(pill, pills);
        }
        if pills > 0.0 {
            pills += PILLS_GAP;
        }
        let note = (!group.aside().is_empty()).then(|| self.line(group.aside(), MEDIUM));
        let aside = note.as_ref().map_or(0.0, |note| HEAD_GAP + note.width);
        let y = self.y;
        let (lines, first, widest) = self.words(
            group.name(),
            (start, y),
            (SEMIBOLD, TEXT),
            room() - start - aside - pills,
        );
        if let Some(note) = note {
            let at = (start + first + HEAD_GAP, y + centered(LINE_H, SMALL_SIZE));
            self.marks.push(Mark::Text(note, at, OVERLAY2));
        }
        self.width = self
            .width
            .max(start + widest)
            .max(start + first + aside + pills);
        self.y += lines * LINE_H;
    }

    fn row(&mut self, group: &Group, row: &Row, labels: f32, values: f32) {
        let y = self.y;
        let start = if group.single() {
            self.glyph(group)
        } else {
            0.0
        };
        let label_tint = if group.single() { TEXT } else { SUBTEXT0 };
        let (label_lines, _, _) = self.words(
            row.label(),
            (start, y),
            (strength(group), label_tint),
            labels - start,
        );
        let content = labels + 2.0 * COLUMN_GAP + BAR_W;
        let end = match row.end() {
            Some(Figure::Pill(pill)) => FIGURE_GAP + self.pill(pill, 0.0),
            Some(Figure::Text(text, tint)) => {
                let line = self.line(text, MEDIUM);
                let width = line.width;
                self.endings.push(Ending {
                    line,
                    short: 0.0,
                    top: y,
                    color: *tint,
                    pill: false,
                });
                FIGURE_GAP + width
            }
            None => 0.0,
        };
        let tint = if row.is_tinted() { row.color() } else { TEXT };
        let weight = if row.percent().is_some() {
            SEMIBOLD
        } else {
            MEDIUM
        };
        let (mut lines, first, widest) = self.words(
            row.value(),
            (content, y),
            (weight, tint),
            room() - content - end,
        );
        let mut across = widest.max(first + end);
        if let Some(percent) = row.percent() {
            let track = content + values + COLUMN_GAP;
            let top = y + (LINE_H - TRACK_H) / 2.0;
            let fill = TRACK_W * f32::from(percent) / 100.0;
            for (length, tint) in [(TRACK_W, SURFACE1), (fill, row.color())] {
                if length > 0.0 {
                    self.marks.push(Mark::Shape(
                        [track, top, length, TRACK_H],
                        color(tint),
                        TRACK_H / 2.0,
                    ));
                }
            }
            across = across.max(values + COLUMN_GAP + TRACK_W + end);
        }
        if !row.under().is_empty() {
            let (under, _, widest) = self.words(
                row.under(),
                (content, y + lines * LINE_H),
                (MEDIUM, SUBTEXT0),
                room() - content,
            );
            lines += under;
            across = across.max(widest);
        }
        let height = lines.max(label_lines) * LINE_H;
        self.marks.push(Mark::Shape(
            [
                labels + COLUMN_GAP,
                y + BAR_INSET,
                BAR_W,
                height - 2.0 * BAR_INSET,
            ],
            color(row.color()),
            BAR_W / 2.0,
        ));
        self.width = self.width.max(content + across);
        self.y += height;
    }

    fn finish(mut self) -> (Vec<Mark>, f32, f32) {
        let width = self.width.ceil();
        for ending in self.endings {
            let right = width - ending.short;
            if ending.pill {
                let wide = ending.line.width.ceil() + 2.0 * TAG_PAD;
                let (left, top) = (right - wide, ending.top + (LINE_H - TAG_H) / 2.0);
                self.marks.push(Mark::Shape(
                    [left, top, wide, TAG_H],
                    tinted(ending.color, TAG_ALPHA),
                    TAG_H / 2.0,
                ));
                self.marks.push(Mark::Text(
                    ending.line,
                    (left + TAG_PAD, top + centered(TAG_H, TAG_SIZE)),
                    ending.color,
                ));
            } else {
                let at = (
                    right - ending.line.width,
                    ending.top + centered(LINE_H, SMALL_SIZE),
                );
                self.marks.push(Mark::Text(ending.line, at, ending.color));
            }
        }
        (self.marks, width, self.y)
    }
}

#[cfg(test)]
#[path = "tooltip_test.rs"]
mod tests;
