//! Acted-out props, jelly nubs and companion animations drawn with [`super::body`].

use std::f32::consts::{PI, TAU};

use super::body::{Scene, Work};
use crate::{
    drawing::{Color, Shape},
    math::{self, rgb, smooth},
    theme::{
        BLUE, CRUST, GREEN, LAVENDER, MAUVE, OVERLAY1, OVERLAY2, PEACH, PINK, SAPPHIRE, SKY, TEAL,
        TEXT, YELLOW,
    },
};

/// Geometry and timing shared between the body pass and its back/front prop passes.
pub(super) struct Frame {
    pub(super) x0: f32,
    pub(super) y0: f32,
    pub(super) side: f32,
    pub(super) pad: f32,
    pub(super) small: bool,
    pub(super) detail: bool,
    pub(super) w: f32,
    pub(super) h: f32,
    pub(super) ground: f32,
    pub(super) base_x: f32,
    pub(super) base_y: f32,
    pub(super) sx: f32,
    pub(super) sy: f32,
    pub(super) g: f32,
    pub(super) sin: f32,
    pub(super) cos: f32,
    pub(super) face_x: f32,
    pub(super) face_y: f32,
    pub(super) color: [f32; 3],
    pub(super) prop: f32,
    pub(super) clock: f32,
    pub(super) mouth: (f32, f32),
    /// Progress `0..1` while a poked asleep bubble's pop burst is visible.
    pub(super) bubble_pop: Option<f32>,
}

impl Frame {
    pub(super) fn at(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let (x, y) = (x * self.sx * self.g, y * self.sy * self.g);
        (
            self.base_x + x * self.cos - y * self.sin,
            self.base_y + x * self.sin + y * self.cos,
        )
    }

    pub(super) fn place(&self, points: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
        points.into_iter().map(|pt| self.at(pt)).collect()
    }

    pub(super) fn face(&self, points: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
        points
            .into_iter()
            .map(|(x, y)| self.at((x + self.face_x, y + self.face_y)))
            .collect()
    }
}

pub(super) fn color([r, g, b]: [f32; 3], a: f32) -> Color {
    [r, g, b, a]
}

pub(super) fn white(a: f32) -> Color {
    [1.0, 1.0, 1.0, a]
}

pub(super) fn mix(from: [f32; 3], to: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| math::mix(from[i], to[i], t))
}

pub(super) fn fill(shapes: &mut Vec<Shape>, points: &[(f32, f32)], color: Color) {
    shapes.push(Shape::Fill {
        points: points.to_vec(),
        color,
    });
}

pub(super) fn stroke(shapes: &mut Vec<Shape>, points: &[(f32, f32)], width: f32, color: Color) {
    shapes.push(Shape::Stroke {
        points: points.to_vec(),
        width,
        color,
    });
}

/// Closes a stroke loop by repeating the first vertex (`Shape::Stroke` leaves paths open).
pub(super) fn stroke_loop(
    shapes: &mut Vec<Shape>,
    points: &[(f32, f32)],
    width: f32,
    color: Color,
) {
    if points.len() < 2 {
        return;
    }
    let mut closed = Vec::with_capacity(points.len() + 1);
    closed.extend_from_slice(points);
    closed.push(points[0]);
    shapes.push(Shape::Stroke {
        points: closed,
        width,
        color,
    });
}

pub(super) fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<(f32, f32)> {
    (0..24)
        .map(|i| {
            let th = i as f32 / 24.0 * TAU;
            (cx + rx * th.cos(), cy + ry * th.sin())
        })
        .collect()
}

/// A quadratic curve from `a` to `b` pulled toward `c`.
pub(super) fn curve(a: (f32, f32), c: (f32, f32), b: (f32, f32)) -> Vec<(f32, f32)> {
    (0..=10)
        .map(|i| {
            let t = i as f32 / 10.0;
            let u = 1.0 - t;
            (
                u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0,
                u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1,
            )
        })
        .collect()
}

/// Search sweep that lingers briefly at the left and right extremes as if peering at clues.
pub(super) fn search_sweep(clock: f32) -> f32 {
    let s = (clock * 1.45).sin();
    s.signum() * s.abs().powf(0.72)
}

/// Lens centre in face-local coordinates when searching, so eyes behind it magnify.
pub(super) fn lens_local(
    scene: Scene,
    small: bool,
    w: f32,
    h: f32,
    clock: f32,
) -> Option<(f32, f32)> {
    if scene != Scene::Work(Work::Searching) {
        return None;
    }
    let sweep = search_sweep(clock);
    let span = if small { 0.20 } else { 0.23 };
    Some((sweep * w * span, -h * 0.52 + (clock * 2.6).cos() * h * 0.06))
}

fn nub(
    shapes: &mut Vec<Shape>,
    f: &Frame,
    face_space: bool,
    (cx, cy): (f32, f32),
    (rx, ry): (f32, f32),
    ang: f32,
) {
    let (sn, cs) = ang.sin_cos();
    let pts: Vec<_> = (0..18)
        .map(|i| {
            let th = i as f32 / 18.0 * TAU;
            let (px, py) = (rx * th.cos(), ry * th.sin());
            (cx + px * cs - py * sn, cy + px * sn + py * cs)
        })
        .collect();
    let placed = if face_space {
        f.face(pts)
    } else {
        f.place(pts)
    };
    fill(shapes, &placed, color(f.color, 0.98));
    let width = if f.small { 1.25 } else { 0.95 };
    let alpha = if f.small { 0.78 } else { 0.42 };
    stroke_loop(shapes, &placed, width, color(rgb(CRUST), alpha));
}

fn baby_jelly(shapes: &mut Vec<Shape>, cx: f32, ground_y: f32, size: f32, tint: u32, small: bool) {
    let bw = size;
    let bh = bw / 1.35;
    let cy = ground_y - bh / 2.0;
    let pts: Vec<_> = (0..28)
        .map(|i| {
            let th = i as f32 / 28.0 * TAU;
            let (c, s) = (th.cos(), th.sin());
            (
                cx + (bw / 2.0) * c.signum() * c.abs().sqrt(),
                cy + (bh / 2.0) * s.signum() * s.abs().sqrt(),
            )
        })
        .collect();
    fill(shapes, &pts, color(rgb(tint), 0.98));
    stroke_loop(
        shapes,
        &pts,
        if small { 1.2 } else { 0.85 },
        color(rgb(CRUST), if small { 0.82 } else { 0.48 }),
    );
    let er = (bw * 0.10).max(if small { 0.95 } else { 0.85 });
    let ink = color(rgb(CRUST), 1.0);
    for side in [-1.0, 1.0] {
        fill(
            shapes,
            &ellipse(cx + side * bw * 0.18, ground_y - bh * 0.52, er, er * 1.2),
            ink,
        );
    }
}

/// Draws companions or props that pass behind the main jelly body.
pub(super) fn paint_back(scene: Scene, f: &Frame, shapes: &mut Vec<Shape>) {
    if scene != Scene::Work(Work::Delegating) || f.prop < 0.02 {
        return;
    }
    let orbit_r = f.side * if f.small { 0.32 } else { 0.35 } * f.prop;
    let baby_sz = f.side * if f.small { 0.28 } else { 0.21 } * f.prop;
    let colors = [PEACH, TEAL];
    for (i, tint) in colors.into_iter().enumerate() {
        let ang = f.clock * 2.1 + i as f32 * PI;
        if ang.sin() < 0.0 {
            let bx = f.base_x + ang.cos() * orbit_r;
            let hop = (f.clock * 5.0 + i as f32 * 2.0).sin().abs() * f.h * 0.30;
            baby_jelly(shapes, bx, f.ground - hop, baby_sz, tint, f.small);
        }
    }
}

/// Draws the active scene's foreground props, nubs and companions.
pub(super) fn paint_front(scene: Scene, f: &Frame, shapes: &mut Vec<Shape>) {
    if f.prop < 0.02 && scene != Scene::Asleep {
        return;
    }
    match scene {
        Scene::Rest => {}
        Scene::Work(Work::Writing) => paint_writing(f, shapes),
        Scene::Work(Work::Reading) => paint_reading(f, shapes),
        Scene::Work(Work::Running) => paint_running(f, shapes),
        Scene::Work(Work::Searching) => paint_searching(f, shapes),
        Scene::Work(Work::Thinking) => paint_thinking(f, shapes),
        Scene::Work(Work::Delegating) => paint_delegating_front(f, shapes),
        Scene::Asking => paint_asking(f, shapes),
        Scene::Loading => paint_loading(f, shapes),
        Scene::Warning => paint_warning(f, shapes),
        Scene::Asleep => paint_asleep(f, shapes),
        Scene::Cheering => paint_cheering(f, shapes),
    }
}

fn paint_writing(f: &Frame, shapes: &mut Vec<Shape>) {
    let t = f.clock;
    let cycle = (t * 0.52).rem_euclid(1.0);
    let writing = cycle < 0.82;
    let prog = if writing {
        cycle / 0.82
    } else {
        1.0 - smooth(0.82, 0.98, cycle)
    };
    let lift_pen = if writing {
        0.0
    } else {
        (smooth(0.82, 0.98, cycle) * PI).sin() * f.h * 0.16
    };
    let fine = if writing {
        (prog * TAU * 4.0).sin() * f.h * if f.small { 0.045 } else { 0.032 }
    } else {
        0.0
    };

    let (w, h, p) = (f.w, f.h, f.prop);
    let pad_l = -w * if f.small { 0.34 } else { 0.30 } * p;
    let pad_r = w * if f.small { 0.28 } else { 0.26 } * p;
    let pad_top = -h * if f.small { 0.28 } else { 0.24 } * p;
    let pad_bot = h * if f.small { 0.06 } else { 0.04 } * p;
    let notepad = f.place(vec![
        (pad_l, pad_top),
        (pad_r, pad_top - h * 0.03),
        (pad_r + w * 0.03, pad_bot),
        (pad_l + w * 0.03, pad_bot + h * 0.03),
    ]);
    fill(shapes, &notepad, white(0.96));
    stroke_loop(
        shapes,
        &notepad,
        if f.small {
            1.25
        } else {
            (f.side * 0.016).max(0.85)
        },
        color(rgb(CRUST), if f.small { 0.85 } else { 0.48 }),
    );

    let line_start = pad_l + w * 0.09;
    let line_end = pad_r - w * 0.05;
    let scrib_x = math::mix(line_start, line_end, prog);
    let scrib_y = -h * 0.08 + fine - lift_pen;

    if f.detail {
        let prev_line = f.place(vec![
            (line_start, -h * 0.165),
            (line_end - w * 0.03, -h * 0.18),
        ]);
        stroke(
            shapes,
            &prev_line,
            (f.side * 0.020).max(1.0),
            color(rgb(OVERLAY1), 0.55),
        );
        if writing && prog > 0.03 {
            let ink_pts: Vec<_> = (0..=10)
                .map(|i| {
                    let u = i as f32 / 10.0 * prog;
                    (
                        math::mix(line_start, line_end, u),
                        -h * 0.08 + (u * TAU * 4.0).sin() * h * 0.022,
                    )
                })
                .collect();
            stroke(
                shapes,
                &f.place(ink_pts),
                (f.side * 0.024).max(1.2),
                color(rgb(PEACH), 0.98),
            );
        }
    } else if writing {
        let bar_line = f.place(vec![(line_start, -h * 0.11), (scrib_x, -h * 0.11)]);
        stroke(shapes, &bar_line, 1.4, color(rgb(CRUST), 0.85));
    }

    let len = w * if f.small { 0.50 } else { 0.40 } * p;
    let thick = w * if f.small { 0.135 } else { 0.072 } * p;
    let ang = -1.16
        + if writing {
            (prog * TAU * 4.0).cos() * 0.06
        } else {
            -0.10
        };
    let (dy_p, dx_p) = ang.sin_cos();
    let (nx, ny) = (-dy_p * thick * 0.5, dx_p * thick * 0.5);
    let tip = (scrib_x, scrib_y);
    let wood = (scrib_x + dx_p * len * 0.25, scrib_y + dy_p * len * 0.25);
    let body_end = (scrib_x + dx_p * len * 0.78, scrib_y + dy_p * len * 0.78);
    let era_end = (scrib_x + dx_p * len, scrib_y + dy_p * len);
    let ink = color(rgb(CRUST), 1.0);

    let outline = f.place(vec![
        tip,
        (wood.0 + nx, wood.1 + ny),
        (era_end.0 + nx, era_end.1 + ny),
        (era_end.0 - nx, era_end.1 - ny),
        (wood.0 - nx, wood.1 - ny),
    ]);
    if f.small {
        stroke_loop(shapes, &outline, 2.2, ink);
    }
    fill(
        shapes,
        &f.place(vec![
            tip,
            (wood.0 + nx, wood.1 + ny),
            (wood.0 - nx, wood.1 - ny),
        ]),
        color(rgb(TEXT), 0.98),
    );
    fill(
        shapes,
        &f.place(vec![
            tip,
            (
                scrib_x + dx_p * len * 0.12 + nx * 0.48,
                scrib_y + dy_p * len * 0.12 + ny * 0.48,
            ),
            (
                scrib_x + dx_p * len * 0.12 - nx * 0.48,
                scrib_y + dy_p * len * 0.12 - ny * 0.48,
            ),
        ]),
        ink,
    );
    fill(
        shapes,
        &f.place(vec![
            (wood.0 + nx, wood.1 + ny),
            (body_end.0 + nx, body_end.1 + ny),
            (body_end.0 - nx, body_end.1 - ny),
            (wood.0 - nx, wood.1 - ny),
        ]),
        color(rgb(YELLOW), 1.0),
    );
    fill(
        shapes,
        &f.place(vec![
            (body_end.0 + nx, body_end.1 + ny),
            (era_end.0 + nx, era_end.1 + ny),
            (era_end.0 - nx, era_end.1 - ny),
            (body_end.0 - nx, body_end.1 - ny),
        ]),
        color(rgb(PINK), 1.0),
    );
    if f.detail {
        stroke_loop(
            shapes,
            &outline,
            (f.side * 0.015).max(0.85),
            color(rgb(CRUST), 0.65),
        );
    }

    let grip = (scrib_x + dx_p * len * 0.40, scrib_y + dy_p * len * 0.40);
    nub(shapes, f, false, grip, (w * 0.095 * p, h * 0.11 * p), ang);
}

fn paint_reading(f: &Frame, shapes: &mut Vec<Shape>) {
    let (w, h, p) = (f.w, f.h, f.prop);
    let bw = w * if f.small { 0.39 } else { 0.36 } * p;
    let bh = h * if f.small { 0.39 } else { 0.34 } * p;
    let by = h * 0.02;
    let dip = bh * if f.small { 0.19 } else { 0.16 };
    let top_y = by - bh;
    let spine_top_y = top_y + dip;
    let spine_bot_y = by + dip * 0.85;

    let cover_l = color(rgb(BLUE), 0.99);
    let cover_r = color(mix(rgb(BLUE), rgb(CRUST), 0.14), 0.99);
    let spine_col = color(mix(rgb(BLUE), rgb(CRUST), 0.28), 0.99);
    let page_top = white(0.99);
    let page_shade = color(mix(rgb(TEXT), rgb(OVERLAY2), 0.28), 0.98);

    // Fanned white page edges peeking above the outer cover toward Jelly.
    let arch_h = bh * if f.small { 0.30 } else { 0.22 };
    let left_arch = curve(
        (-bw * 0.94, top_y + bh * 0.04),
        (-bw * 0.48, top_y - arch_h),
        (0.0, spine_top_y - bh * 0.04),
    );
    let mut left_poly = left_arch.clone();
    left_poly.push((0.0, spine_top_y + bh * 0.06));
    left_poly.push((-bw * 0.94, top_y + bh * 0.15));
    fill(shapes, &f.place(left_poly), page_top);

    let right_arch = curve(
        (0.0, spine_top_y - bh * 0.04),
        (bw * 0.48, top_y - arch_h),
        (bw * 0.94, top_y + bh * 0.04),
    );
    let mut right_poly = right_arch.clone();
    right_poly.push((bw * 0.94, top_y + bh * 0.15));
    right_poly.push((0.0, spine_top_y + bh * 0.06));
    fill(shapes, &f.place(right_poly), page_shade);

    let rim_w = if f.small {
        1.15
    } else {
        (f.side * 0.015).max(0.8)
    };
    let rim_col = color(rgb(CRUST), if f.small { 0.72 } else { 0.45 });
    stroke(shapes, &f.place(left_arch), rim_w, rim_col);
    stroke(shapes, &f.place(right_arch), rim_w, rim_col);

    if f.detail {
        let leaf_col = color(rgb(OVERLAY1), 0.45);
        let leaf_w = (f.side * 0.012).max(0.7);
        let left_leaf = curve(
            (-bw * 0.86, top_y + bh * 0.06),
            (-bw * 0.45, top_y - arch_h * 0.55),
            (0.0, spine_top_y),
        );
        let right_leaf = curve(
            (0.0, spine_top_y),
            (bw * 0.45, top_y - arch_h * 0.55),
            (bw * 0.86, top_y + bh * 0.06),
        );
        stroke(shapes, &f.place(left_leaf), leaf_w, leaf_col);
        stroke(shapes, &f.place(right_leaf), leaf_w, leaf_col);
    }

    // Turning page curling from viewer-left (Jelly's right) across to viewer-right.
    let cycle = (f.clock * 0.85).rem_euclid(3.0);
    let turn_lift = if cycle > 2.60 {
        (smooth(2.60, 2.98, cycle) * PI).sin()
    } else {
        0.0
    };
    if cycle > 2.60 {
        let frac = smooth(2.60, 2.98, cycle);
        let ang = PI * (1.0 - frac);
        let arc_boost = if f.small { 0.72 } else { 0.58 };
        let tip_x = ang.cos() * bw * 0.94;
        let tip_y = top_y + bh * 0.02 - ang.sin() * bh * arc_boost;
        let ctrl_x = tip_x * 0.42;
        let ctrl_y = spine_top_y - bh * 0.25 - ang.sin() * bh * (arc_boost * 0.85);
        let edge = curve(
            (0.0, spine_top_y - bh * 0.02),
            (ctrl_x, ctrl_y),
            (tip_x, tip_y),
        );
        let back = curve(
            (tip_x * 0.96, tip_y + bh * 0.18),
            (ctrl_x * 0.9, ctrl_y + bh * 0.18),
            (0.0, spine_top_y + bh * 0.09),
        );
        let mut sheet = edge.clone();
        sheet.extend(back);
        let turn_col = if frac < 0.5 {
            white(0.99)
        } else {
            color(mix(rgb(TEXT), rgb(LAVENDER), 0.10), 0.99)
        };
        fill(shapes, &f.place(sheet), turn_col);
        stroke(
            shapes,
            &f.place(edge),
            if f.small {
                1.2
            } else {
                (f.side * 0.016).max(0.85)
            },
            color(rgb(CRUST), if f.small { 0.72 } else { 0.42 }),
        );
    }

    // Outer book cover facing the viewer.
    let spine_w = bw * if f.small { 0.14 } else { 0.11 };
    fill(
        shapes,
        &f.place(vec![
            (-bw, top_y + bh * 0.06),
            (-spine_w, spine_top_y + bh * 0.02),
            (-spine_w, spine_bot_y),
            (-bw * 0.94, by),
        ]),
        cover_l,
    );
    fill(
        shapes,
        &f.place(vec![
            (spine_w, spine_top_y + bh * 0.02),
            (bw, top_y + bh * 0.06),
            (bw * 0.94, by),
            (spine_w, spine_bot_y),
        ]),
        cover_r,
    );
    fill(
        shapes,
        &f.place(vec![
            (-spine_w, spine_top_y + bh * 0.02),
            (spine_w, spine_top_y + bh * 0.02),
            (spine_w, spine_bot_y),
            (-spine_w, spine_bot_y),
        ]),
        spine_col,
    );
    stroke_loop(
        shapes,
        &f.place(vec![
            (-bw, top_y + bh * 0.06),
            (0.0, spine_top_y + bh * 0.02),
            (bw, top_y + bh * 0.06),
            (bw * 0.94, by),
            (0.0, spine_bot_y),
            (-bw * 0.94, by),
        ]),
        if f.small {
            1.3
        } else {
            (f.side * 0.017).max(0.9)
        },
        color(rgb(CRUST), if f.small { 0.85 } else { 0.62 }),
    );

    if f.detail {
        stroke(
            shapes,
            &f.place(vec![
                (-bw * 0.72, top_y + bh * 0.34),
                (-bw * 0.32, top_y + bh * 0.42),
            ]),
            (f.side * 0.018).max(1.0),
            color(rgb(TEXT), 0.32),
        );
        stroke(
            shapes,
            &f.place(vec![
                (bw * 0.32, top_y + bh * 0.42),
                (bw * 0.72, top_y + bh * 0.34),
            ]),
            (f.side * 0.018).max(1.0),
            color(rgb(TEXT), 0.22),
        );
        fill(
            shapes,
            &f.place(vec![
                (-spine_w * 0.55, spine_bot_y - bh * 0.02),
                (spine_w * 0.55, spine_bot_y - bh * 0.02),
                (spine_w * 0.55, spine_bot_y + bh * 0.22),
                (0.0, spine_bot_y + bh * 0.14),
                (-spine_w * 0.55, spine_bot_y + bh * 0.22),
            ]),
            color(rgb(PEACH), 0.95),
        );
    }

    let flick_y = -turn_lift * bh * 0.45;
    let flick_x = turn_lift * bw * 0.14;
    nub(
        shapes,
        f,
        false,
        (-bw * 0.96 + flick_x, by - bh * 0.42 + flick_y),
        (w * 0.095 * p, h * 0.11 * p),
        -0.22 + turn_lift * 0.45,
    );
    nub(
        shapes,
        f,
        false,
        (bw * 0.96, by - bh * 0.42),
        (w * 0.095 * p, h * 0.11 * p),
        0.22,
    );
}

fn paint_running(f: &Frame, shapes: &mut Vec<Shape>) {
    let (w, h, p) = (f.w, f.h, f.prop);
    let kw = w * if f.small { 0.45 } else { 0.42 } * p;
    let kh = h * if f.small { 0.30 } else { 0.22 } * p;
    let ky = h * 0.01;
    let slab = f.place(vec![
        (-kw, ky - kh),
        (kw, ky - kh),
        (kw * 1.06, ky + kh * 0.26),
        (-kw * 1.06, ky + kh * 0.26),
    ]);
    fill(shapes, &slab, color(rgb(CRUST), 0.97));
    stroke_loop(
        shapes,
        &slab,
        if f.small {
            1.25
        } else {
            (f.side * 0.02).max(1.0)
        },
        color(rgb(TEAL), if f.small { 0.92 } else { 0.75 }),
    );

    let blink_on = ((f.clock * 4.5).floor() as i32).rem_euclid(2) == 0;
    if f.detail {
        stroke(
            shapes,
            &f.place(vec![
                (-kw * 0.56, ky - kh * 0.65),
                (-kw * 0.35, ky - kh * 0.38),
                (-kw * 0.56, ky - kh * 0.12),
            ]),
            (f.side * 0.024).max(1.2),
            color(rgb(GREEN), 0.95),
        );
        if blink_on {
            stroke(
                shapes,
                &f.place(vec![
                    (-kw * 0.22, ky - kh * 0.16),
                    (kw * 0.12, ky - kh * 0.16),
                ]),
                (f.side * 0.028).max(1.4),
                color(rgb(TEAL), 0.95),
            );
        }
    } else {
        stroke(
            shapes,
            &f.place(vec![
                (-kw * 0.52, ky - kh * 0.68),
                (-kw * 0.20, ky - kh * 0.38),
                (-kw * 0.52, ky - kh * 0.08),
            ]),
            1.35,
            color(rgb(GREEN), 1.0),
        );
        if blink_on {
            fill(
                shapes,
                &f.place(vec![
                    (kw * 0.02, ky - kh * 0.68),
                    (kw * 0.44, ky - kh * 0.68),
                    (kw * 0.44, ky - kh * 0.10),
                    (kw * 0.02, ky - kh * 0.10),
                ]),
                color(rgb(GREEN), 1.0),
            );
        }
    }

    let drum = f.clock * 14.0;
    let amp = h * if f.small { 0.34 } else { 0.20 };
    let l_up = drum.sin().max(0.0) * amp;
    let r_up = (-drum.sin()).max(0.0) * amp;
    let nr = (
        w * if f.small { 0.12 } else { 0.10 } * p,
        h * if f.small { 0.13 } else { 0.11 } * p,
    );
    nub(
        shapes,
        f,
        false,
        (-kw * 0.64, ky - kh * 0.72 - l_up),
        nr,
        -0.2,
    );
    nub(
        shapes,
        f,
        false,
        (kw * 0.64, ky - kh * 0.72 - r_up),
        nr,
        0.2,
    );

    if f.detail {
        let sp = (f.clock * 3.0).rem_euclid(1.0);
        let sxp = w * 0.36 + sp * w * 0.10;
        let syp = -h * 0.78 - sp * h * 0.22;
        let a = (sp * PI).sin() * 0.85;
        let sr = f.side * 0.028 * (1.0 - sp * 0.4);
        fill(
            shapes,
            &f.place(ellipse(sxp, syp, sr, sr)),
            color(rgb(TEAL), a),
        );
    }
}

fn paint_searching(f: &Frame, shapes: &mut Vec<Shape>) {
    let Some((lx, ly)) = lens_local(Scene::Work(Work::Searching), f.small, f.w, f.h, f.clock)
    else {
        return;
    };
    let (w, h, p) = (f.w, f.h, f.prop);
    let lr = w * if f.small { 0.27 } else { 0.20 } * p;
    let h_ang: f32 = 1.12;
    let (hs, hc) = h_ang.sin_cos();
    let hx0 = lx + hc * lr;
    let hy0 = ly + hs * lr;
    let hx1 = lx + hc * (lr + w * 0.19 * p);
    let hy1 = ly + hs * (lr + w * 0.19 * p);
    let handle = f.face(vec![(hx0, hy0), (hx1, hy1)]);
    stroke(
        shapes,
        &handle,
        if f.small {
            2.6
        } else {
            (f.side * 0.06).max(2.0)
        },
        color(rgb(CRUST), 1.0),
    );
    stroke(
        shapes,
        &handle,
        if f.small {
            1.1
        } else {
            (f.side * 0.03).max(1.0)
        },
        color(rgb(TEXT), 0.92),
    );

    let rim = f.face(ellipse(lx, ly, lr, lr));
    fill(
        shapes,
        &rim,
        color(rgb(SKY), if f.small { 0.28 } else { 0.24 }),
    );
    if f.detail {
        let glint = f.face(vec![
            (lx - lr * 0.44, ly - lr * 0.18),
            (lx - lr * 0.14, ly - lr * 0.48),
        ]);
        stroke(shapes, &glint, (f.side * 0.024).max(1.2), white(0.65));
    }
    stroke_loop(
        shapes,
        &rim,
        if f.small {
            2.4
        } else {
            (f.side * 0.05).max(1.8)
        },
        color(rgb(CRUST), 1.0),
    );
    stroke_loop(
        shapes,
        &rim,
        if f.small {
            1.2
        } else {
            (f.side * 0.025).max(1.0)
        },
        white(0.98),
    );
    nub(
        shapes,
        f,
        true,
        ((hx0 + hx1) * 0.58, (hy0 + hy1) * 0.58),
        (w * 0.088 * p, h * 0.098 * p),
        h_ang,
    );
}

fn paint_thinking(f: &Frame, shapes: &mut Vec<Shape>) {
    let (w, h, p) = (f.w, f.h, f.prop);
    nub(
        shapes,
        f,
        false,
        (w * 0.22, -h * 0.16),
        (
            w * if f.small { 0.115 } else { 0.10 } * p,
            h * if f.small { 0.125 } else { 0.11 } * p,
        ),
        -0.35,
    );
    let top_of_body = f.base_y - h * f.sy * f.g;
    let min_y = f.y0 + f.pad + f.side * if f.small { 0.10 } else { 0.06 };
    let rise_span = (top_of_body - min_y).max(f.side * 0.14);
    for i in 0..3 {
        let phase = (f.clock * 0.52 + i as f32 / 3.0).rem_euclid(1.0);
        let bx = f.base_x + w * (0.18 + phase * 0.16 + (phase * PI).sin() * 0.05);
        let by = top_of_body - phase * rise_span;
        let br = if f.small {
            f.side * (0.045 + phase * 0.062) * (1.0 - phase * 0.2) * p
        } else {
            f.side * (0.028 + phase * 0.036) * (1.0 - phase * 0.25) * p
        };
        let alpha = (phase * PI).sin() * if f.small { 0.96 } else { 0.88 };
        if f.small {
            fill(
                shapes,
                &ellipse(bx, by, br + 0.85, br + 0.85),
                color(rgb(CRUST), alpha * 0.85),
            );
            fill(
                shapes,
                &ellipse(bx, by, br, br),
                color(mix(rgb(MAUVE), [1.0, 1.0, 1.0], 0.45), alpha),
            );
        } else {
            fill(shapes, &ellipse(bx, by, br, br), color(rgb(MAUVE), alpha));
            fill(
                shapes,
                &ellipse(bx - br * 0.28, by - br * 0.28, br * 0.28, br * 0.28),
                white(alpha * 0.5),
            );
        }
    }
}

fn paint_delegating_front(f: &Frame, shapes: &mut Vec<Shape>) {
    let orbit_r = f.side * if f.small { 0.32 } else { 0.35 } * f.prop;
    let baby_sz = f.side * if f.small { 0.28 } else { 0.21 } * f.prop;
    let colors = [PEACH, TEAL];
    for (i, tint) in colors.into_iter().enumerate() {
        let ang = f.clock * 2.1 + i as f32 * PI;
        if ang.sin() >= 0.0 {
            let bx = f.base_x + ang.cos() * orbit_r;
            let hop = (f.clock * 5.0 + i as f32 * 2.0).sin().abs() * f.h * 0.30;
            baby_jelly(shapes, bx, f.ground + 1.0 - hop, baby_sz, tint, f.small);
        }
    }
}

fn paint_asking(f: &Frame, shapes: &mut Vec<Shape>) {
    let (w, h, p) = (f.w, f.h, f.prop);
    let wave = (f.clock * 9.0).sin();
    let arm_x = w * 0.36 + wave * w * if f.small { 0.085 } else { 0.055 };
    let arm_y = -h * if f.small { 0.90 } else { 0.88 } - wave.abs() * h * 0.06;
    nub(
        shapes,
        f,
        false,
        (arm_x, arm_y),
        (
            w * if f.small { 0.15 } else { 0.11 } * p,
            h * if f.small { 0.21 } else { 0.15 } * p,
        ),
        0.30 + wave * 0.45,
    );
    let alpha = 0.55 + 0.40 * wave.abs();
    let tick_w = if f.small {
        1.2
    } else {
        (f.side * 0.022).max(1.1)
    };
    let tick_col = color(rgb(YELLOW), alpha);
    stroke(
        shapes,
        &f.place(vec![
            (arm_x + w * 0.13, arm_y - h * 0.10),
            (arm_x + w * 0.20, arm_y - h * 0.01),
        ]),
        tick_w,
        tick_col,
    );
    stroke(
        shapes,
        &f.place(vec![
            (arm_x + w * 0.14, arm_y + h * 0.05),
            (arm_x + w * 0.20, arm_y + h * 0.13),
        ]),
        tick_w,
        tick_col,
    );
}

fn paint_loading(f: &Frame, shapes: &mut Vec<Shape>) {
    let (w, h, p) = (f.w, f.h, f.prop);
    let orbs = [rgb(SAPPHIRE), [1.0, 1.0, 1.0], rgb(LAVENDER)];
    let r = f.side * if f.small { 0.086 } else { 0.048 } * p;
    let top_of_body = f.base_y - h * f.sy * f.g;
    let base_arc_y = top_of_body - r * 0.4;
    let inset = if f.small { 0.8 } else { 1.0 };
    let arc_h = (base_arc_y - (f.y0 + f.pad + r + inset)).max(f.side * 0.08);
    let arc_w = (w * 0.48).min(f.side * 0.5 - f.pad - r - inset);
    let ink = color(rgb(CRUST), 1.0);
    for (i, tint) in orbs.into_iter().enumerate() {
        let ph = f.clock * 2.3 + i as f32 * (TAU / 3.0);
        let ox = f.base_x + ph.cos() * arc_w;
        let oy = base_arc_y - ph.sin().abs() * arc_h;
        if f.small {
            fill(shapes, &ellipse(ox, oy, r + 0.9, r + 0.9), ink);
        }
        fill(shapes, &ellipse(ox, oy, r, r), color(tint, 0.98));
        if f.detail {
            fill(
                shapes,
                &ellipse(ox - r * 0.3, oy - r * 0.3, r * 0.3, r * 0.3),
                white(0.65),
            );
        }
    }
    let j = (f.clock * 4.6).sin();
    nub(
        shapes,
        f,
        false,
        (-w * 0.44, -h * 0.44 + j * h * 0.09),
        (w * 0.095 * p, h * 0.105 * p),
        -0.4,
    );
    nub(
        shapes,
        f,
        false,
        (w * 0.44, -h * 0.44 - j * h * 0.09),
        (w * 0.095 * p, h * 0.105 * p),
        0.4,
    );
}

fn paint_warning(f: &Frame, shapes: &mut Vec<Shape>) {
    let drop = (f.clock * 0.85).rem_euclid(1.0);
    let grow_d = smooth(0.0, 0.22, drop);
    let fade_d = 1.0 - smooth(0.78, 1.0, drop);
    let dx_s = f.w * 0.34;
    let dy_s = -f.h * (0.82 - drop * 0.34);
    let dr = f.side * if f.small { 0.112 } else { 0.064 } * grow_d * f.prop;
    if dr <= 0.5 {
        return;
    }
    let pts: Vec<_> = (0..16)
        .map(|i| {
            let th = i as f32 / 16.0 * TAU;
            (
                dx_s + th.sin() * dr * (0.74 + 0.26 * (th * 0.5).sin()),
                dy_s - th.cos() * dr * 1.24,
            )
        })
        .collect();
    let placed = f.place(pts);
    let drop_rgb = if f.small {
        mix(rgb(SKY), [1.0, 1.0, 1.0], 0.25)
    } else {
        rgb(SKY)
    };
    fill(shapes, &placed, color(drop_rgb, 0.96 * fade_d));
    stroke_loop(
        shapes,
        &placed,
        if f.small {
            1.25
        } else {
            (f.side * 0.015).max(0.8)
        },
        color(rgb(CRUST), if f.small { 0.9 } else { 0.55 } * fade_d),
    );
    if f.detail {
        fill(
            shapes,
            &f.place(ellipse(
                dx_s - dr * 0.22,
                dy_s + dr * 0.14,
                dr * 0.22,
                dr * 0.28,
            )),
            white(0.7 * fade_d),
        );
    }
}

fn paint_asleep(f: &Frame, shapes: &mut Vec<Shape>) {
    let (mx, my) = f.mouth;
    if let Some(pop) = f.bubble_pop {
        if f.detail && pop < 0.25 {
            let p = pop / 0.25;
            for i in 0..5 {
                let a = i as f32 / 5.0 * TAU;
                let r1 = f.side * (0.035 + p * 0.085);
                let r2 = r1 + f.side * 0.035;
                let (sa, ca) = a.sin_cos();
                stroke(
                    shapes,
                    &f.face(vec![
                        (mx + ca * r1, my + sa * r1),
                        (mx + ca * r2, my + sa * r2),
                    ]),
                    1.3,
                    color(rgb(TEXT), 1.0 - p),
                );
            }
        }
        return;
    }
    let breath = ((f.clock * 1.5).sin() + 1.0) * 0.5;
    let br = f.side * if f.small { 0.128 } else { 0.088 } * (0.56 + 0.52 * breath);
    let bx = mx + f.w * 0.13;
    let by = my + f.h * 0.04 - br * 0.30;
    let bubble = f.face(ellipse(bx, by, br, br * 0.92));
    fill(
        shapes,
        &bubble,
        color(rgb(SKY), if f.small { 0.58 } else { 0.34 }),
    );
    stroke_loop(
        shapes,
        &bubble,
        if f.small {
            1.25
        } else {
            (f.side * 0.022).max(1.0)
        },
        white(if f.small { 0.92 } else { 0.78 }),
    );
    fill(
        shapes,
        &f.face(ellipse(
            bx - br * 0.32,
            by - br * 0.32,
            br * 0.26,
            br * 0.18,
        )),
        white(0.82),
    );
}

fn paint_cheering(f: &Frame, shapes: &mut Vec<Shape>) {
    let (w, h, p) = (f.w, f.h, f.prop);
    let bounce = (f.clock * 7.5).sin() * 0.10;
    let nr = (
        w * if f.small { 0.125 } else { 0.10 } * p,
        h * if f.small { 0.165 } else { 0.14 } * p,
    );
    nub(shapes, f, false, (-w * 0.42, -h * 0.85), nr, -0.42 + bounce);
    nub(shapes, f, false, (w * 0.42, -h * 0.85), nr, 0.42 - bounce);

    let cols = [YELLOW, PINK, SKY, GREEN];
    let count = if f.small { 3 } else { 4 };
    for (i, tint) in cols.into_iter().take(count).enumerate() {
        let sp = (f.clock * 1.25 + i as f32 / count as f32).rem_euclid(1.0);
        let a = -PI
            * if f.small {
                0.20 + i as f32 * 0.30
            } else {
                0.16 + i as f32 * 0.22
            };
        let dist = f.side * (0.29 + sp * 0.14);
        let sr = f.side * if f.small { 0.082 } else { 0.042 } * (sp * PI).sin();
        if sr <= 0.4 {
            continue;
        }
        let sxp = (f.base_x + a.cos() * dist).clamp(f.x0 + f.pad + sr, f.x0 + f.side - f.pad - sr);
        let syp = (f.base_y - h * 0.56 + a.sin() * dist * 0.92)
            .clamp(f.y0 + f.pad + sr, f.y0 + f.side - f.pad - sr);
        let diamond = [
            (sxp, syp - sr),
            (sxp + sr * 0.72, syp),
            (sxp, syp + sr),
            (sxp - sr * 0.72, syp),
        ];
        let alpha = (sp * PI).sin();
        if f.small {
            stroke_loop(shapes, &diamond, 1.4, color(rgb(CRUST), alpha * 0.85));
        }
        fill(shapes, &diamond, color(rgb(tint), alpha));
    }
}
