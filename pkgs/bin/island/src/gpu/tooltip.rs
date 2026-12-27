//! Lays a [`Tooltip`] out into sprites, centered under the pointer (above it when there is no room
//! below) and kept on the surface, long text wrapped rather than cut.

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
    theme::{ACCENT, FONT, SHADOW_ALPHA, SUBTEXT0, SURFACE, SURFACE_BORDER_ALPHA, SURFACE1, TEXT},
    tooltip::{AgendaRow, MeterGroup, Tooltip},
    ui::SMALL_SIZE,
};

const GAP: f32 = 24.0;
/// Above the pointer, when there is no room below.
const ABOVE_GAP: f32 = 8.0;
/// The widest its content grows before text wraps.
const MOST_W: f32 = 480.0;
const EDGE: f32 = 4.0;
const LEADING: f32 = 1.618;
const PAD: (f32, f32) = (12.0, 7.0);
const RADIUS: f32 = 10.0;
const RULE_GAP: f32 = 6.0;
const RULE_ALPHA: u8 = 0x99;
const COLUMN_GAP: f32 = 10.0;
const BAR_W: f32 = 2.0;
const TAG_SIZE: f32 = 11.0;
const TAG_H: f32 = 16.0;
const TAG_PAD: f32 = 6.0;
const TAG_GAP: f32 = 6.0;
const TAG_ALPHA: u8 = 0x33;

/// Something placed from the top left of the tooltip's content.
enum Mark {
    Icon(PathBuf, [f32; 4], u32),
    Text(Rc<Line>, (f32, f32), u32),
    Shape([f32; 4], [f32; 4], f32),
    /// A line across the whole tooltip, this far down.
    Rule(f32),
}

pub fn sprites(
    painter: &mut Painter,
    gpu: &Gpu,
    tooltip: &Tooltip,
    pointer: (f32, f32),
    scale: f32,
    out: &mut Vec<Sprite>,
) {
    let row = (SMALL_SIZE * LEADING).round();
    let (marks, width, height) = match tooltip {
        Tooltip::Text(text) => lines(painter, text, row, scale),
        Tooltip::Meters { groups, footer } => {
            meters(painter, groups, footer.as_deref(), row, scale)
        }
        Tooltip::Agenda { heading, rows } => agenda(painter, heading, rows, row, scale, false),
        Tooltip::Details { heading, rows } => agenda(painter, heading, rows, row, scale, true),
    };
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

/// Where text of `size` starts down a row `row` high, so it sits in its middle.
fn centered(row: f32, size: f32) -> f32 {
    (row - size * 1.2) / 2.0
}

/// How wide its content may grow before text wraps.
fn room() -> f32 {
    MOST_W.min(SURFACE_W - 2.0 * (EDGE + PAD.0))
}

/// `text` broken into rows no wider than `room`, none of it cut.
fn wrapped(painter: &mut Painter, text: &str, weight: u16, room: f32, scale: f32) -> Vec<Rc<Line>> {
    let fit = Fit {
        room: Some(room),
        wraps: true,
        ellipsis: false,
        most: None,
    };
    painter.fitted(FONT, text, (SMALL_SIZE, weight), fit, scale)
}

/// Rows of `tint` from `top` down, each as wide as it is; how far across the widest reaches.
fn stack(
    marks: &mut Vec<Mark>,
    rows: Vec<Rc<Line>>,
    (x, top): (f32, f32),
    row: f32,
    tint: u32,
) -> f32 {
    let mut width: f32 = 0.0;
    for (index, line) in rows.into_iter().enumerate() {
        width = width.max(line.width);
        let y = top + index as f32 * row + centered(row, SMALL_SIZE);
        marks.push(Mark::Text(line, (x, y), tint));
    }
    width
}

fn lines(painter: &mut Painter, text: &str, row: f32, scale: f32) -> (Vec<Mark>, f32, f32) {
    let mut marks = Vec::new();
    let rows = wrapped(painter, text, MEDIUM, room(), scale);
    let height = rows.len() as f32 * row;
    let width = stack(&mut marks, rows, (0.0, 0.0), row, TEXT);
    (marks, width, height)
}

/// The heading, a rule, then each row: its time right-aligned in a column, a bar in its color as
/// tall as the row, and its title, tag and detail beside.
fn agenda(
    painter: &mut Painter,
    heading: &str,
    rows: &[AgendaRow],
    row: f32,
    scale: f32,
    align_tags: bool,
) -> (Vec<Mark>, f32, f32) {
    let mut marks = Vec::new();
    let room = room();
    let heading = wrapped(painter, heading, SEMIBOLD, room, scale);
    let mut y = heading.len() as f32 * row;
    let mut width = stack(&mut marks, heading, (0.0, 0.0), row, TEXT);
    if rows.is_empty() {
        return (marks, width, y);
    }
    y += RULE_GAP;
    marks.push(Mark::Rule(y));
    y += 1.0 + RULE_GAP;
    let times: Vec<_> = rows
        .iter()
        .map(|entry| painter.line(&entry.time, SMALL_SIZE, MEDIUM, scale))
        .collect();
    let column = times.iter().map(|line| line.width).fold(0.0, f32::max);
    let content = column + COLUMN_GAP + BAR_W + COLUMN_GAP;
    let text_room = (room - content).max(row);
    let text_y = centered(row, SMALL_SIZE);
    let mut tags = Vec::new();
    for (index, (entry, time)) in rows.iter().zip(times).enumerate() {
        if align_tags && index > 0 {
            y += RULE_GAP;
        }
        let tag = entry
            .tag
            .as_ref()
            .map(|tag| painter.line(tag, TAG_SIZE, MEDIUM, scale));
        let pill_w = tag.as_ref().map(|tag| tag.width + 2.0 * TAG_PAD);
        let title_room = (text_room - pill_w.map_or(0.0, |pill_w| pill_w + TAG_GAP)).max(row);
        let titles = wrapped(painter, &entry.title, MEDIUM, title_room, scale);
        let first_w = titles.first().map_or(0.0, |line| line.width);
        let details = entry
            .detail
            .as_ref()
            .map(|detail| wrapped(painter, detail, MEDIUM, text_room, scale))
            .unwrap_or_default();
        let (title_rows, detail_rows) = (titles.len() as f32, details.len() as f32);
        marks.push(Mark::Text(
            Rc::clone(&time),
            (column - time.width, y + text_y),
            SUBTEXT0,
        ));
        marks.push(Mark::Shape(
            [
                column + COLUMN_GAP,
                y,
                BAR_W,
                (title_rows + detail_rows) * row,
            ],
            color(entry.color),
            BAR_W / 2.0,
        ));
        let mut across = stack(&mut marks, titles, (content, y), row, TEXT);
        if let (Some(tag), Some(pill_w)) = (tag, pill_w) {
            let x = content + first_w + TAG_GAP;
            across = across.max(first_w + TAG_GAP + pill_w);
            tags.push((tag, x, y, pill_w, entry.color));
        }
        let detail_top = y + title_rows * row;
        across = across.max(stack(
            &mut marks,
            details,
            (content, detail_top),
            row,
            SUBTEXT0,
        ));
        width = width.max(content + across);
        y = detail_top + detail_rows * row;
    }
    for (tag, x, top, pill_w, tint) in tags {
        let (left, tint) = if align_tags {
            (width - pill_w, tint)
        } else {
            (x, ACCENT)
        };
        let top = top + ((row - TAG_H) / 2.0).round();
        marks.push(Mark::Shape(
            [left, top, pill_w, TAG_H],
            tinted(tint, TAG_ALPHA),
            TAG_H / 2.0,
        ));
        marks.push(Mark::Text(
            tag,
            (left + TAG_PAD, top + centered(TAG_H, TAG_SIZE)),
            tint,
        ));
    }
    (marks, width, y)
}

fn meters(
    painter: &mut Painter,
    groups: &[MeterGroup],
    footer: Option<&str>,
    row: f32,
    scale: f32,
) -> (Vec<Mark>, f32, f32) {
    const ICON: f32 = 16.0;
    const TRACK: f32 = 85.0;
    const THICKNESS: f32 = 3.0;
    let mut marks = Vec::new();
    let mut label_w: f32 = 54.0;
    let mut value_w: f32 = 36.0;
    let mut detail_w: f32 = 105.0;
    for entry in groups.iter().flat_map(|group| &group.rows) {
        label_w = label_w.max(painter.line(&entry.label, SMALL_SIZE, MEDIUM, scale).width);
        value_w = value_w.max(
            painter
                .line(&entry.value, SMALL_SIZE, SEMIBOLD, scale)
                .width,
        );
        let mut detail = painter.line(&entry.detail, SMALL_SIZE, MEDIUM, scale).width;
        if !entry.detail_label.is_empty() {
            detail += painter
                .line(&entry.detail_label, SMALL_SIZE, MEDIUM, scale)
                .width
                + RULE_GAP;
        }
        detail_w = detail_w.max(detail);
    }
    let value_w = value_w.ceil();
    let detail_w = detail_w.ceil();
    let fixed = TRACK + value_w + detail_w + 3.0 * COLUMN_GAP;
    label_w = label_w.ceil().min(room() - fixed);
    let width = label_w + fixed;
    let track_x = label_w + COLUMN_GAP;
    let value_end = width - detail_w - COLUMN_GAP;
    let text_y = centered(row, SMALL_SIZE);
    let mut y = 0.0;
    for group in groups {
        if y > 0.0 {
            marks.push(Mark::Rule(y + RULE_GAP));
            y += 2.0 * RULE_GAP + 1.0;
        }
        marks.push(Mark::Icon(
            group.icon.clone(),
            [0.0, y + ((row - ICON) / 2.0).round(), ICON, ICON],
            group.color,
        ));
        let indent = ICON + RULE_GAP;
        let title = wrapped(painter, &group.title, SEMIBOLD, width - indent, scale);
        let height = title.len() as f32 * row;
        stack(&mut marks, title, (indent, y), row, TEXT);
        y += height;
        for entry in &group.rows {
            let labels = wrapped(painter, &entry.label, MEDIUM, label_w, scale);
            let height = labels.len().max(1) as f32 * row;
            stack(&mut marks, labels, (0.0, y), row, SUBTEXT0);
            let middle = y + height / 2.0;
            let track_y = (middle - THICKNESS / 2.0).round();
            let fill = TRACK * f32::from(entry.percent) / 100.0;
            for (length, tint) in [(TRACK, SURFACE1), (fill, entry.color)] {
                if length > 0.0 {
                    marks.push(Mark::Shape(
                        [track_x, track_y, length, THICKNESS],
                        color(tint),
                        THICKNESS / 2.0,
                    ));
                }
            }
            let top = middle - row / 2.0 + text_y;
            if !entry.detail_label.is_empty() {
                let line = painter.line(&entry.detail_label, SMALL_SIZE, MEDIUM, scale);
                marks.push(Mark::Text(line, (width - detail_w, top), SUBTEXT0));
            }
            for (text, weight, end, tint) in [
                (&entry.value, SEMIBOLD, value_end, entry.color),
                (&entry.detail, MEDIUM, width, SUBTEXT0),
            ] {
                let line = painter.line(text, SMALL_SIZE, weight, scale);
                let at = (end - line.width, top);
                marks.push(Mark::Text(line, at, tint));
            }
            y += height;
        }
        for (note, tint) in &group.notes {
            let lines = wrapped(painter, note, MEDIUM, width, scale);
            let height = lines.len() as f32 * row;
            stack(&mut marks, lines, (0.0, y), row, *tint);
            y += height;
        }
    }
    if let Some(footer) = footer {
        marks.push(Mark::Rule(y + RULE_GAP));
        y += 2.0 * RULE_GAP + 1.0;
        let line = painter.line(footer, SMALL_SIZE, MEDIUM, scale);
        let x = width - line.width;
        marks.push(Mark::Text(line, (x, y + text_y), SUBTEXT0));
        y += row;
    }
    (marks, width, y)
}

#[cfg(test)]
#[path = "tooltip_test.rs"]
mod tests;
