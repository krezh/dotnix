//! The lock drawn without a graphics card: the field in the middle of a dark screen.

use std::panic::{AssertUnwindSafe, catch_unwind};

use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use resvg::{
    tiny_skia::{FillRule, Paint, Path, PathBuilder, Pixmap, Stroke, Transform},
    usvg,
};
use tracing::warn;

use super::{
    entry::Phase,
    field::{DOT, DOT_GAP, HEIGHT, ICON, ICON_INSET, RADIUS, SAYS_ROOM, WIDTH},
    ground::Ground,
};
use crate::{
    glyphs::bundled,
    theme::{ACCENT, BASE, CRUST, FONT, OVERLAY0, RED, SUBTEXT1, SURFACE1, TEXT},
};

const MOST_DOTS: usize = 12;
const LETTERS: f32 = 16.0;

/// What there is to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub phase: Phase,
    pub dots: usize,
    pub says: Option<String>,
}

/// Letters, which take a while to get and which the lock can do without.
pub struct Letters {
    fonts: FontSystem,
    swash: SwashCache,
}

impl Letters {
    pub fn new() -> Option<Self> {
        catch_unwind(|| Self {
            fonts: FontSystem::new(),
            swash: SwashCache::new(),
        })
        .ok()
    }

    /// `text` with its middle at `middle`, no wider than `room`.
    fn write(&mut self, to: &mut Pixmap, text: &str, middle: (f32, f32), size: f32, room: f32) {
        let attrs = Attrs::new().family(Family::Name(FONT)).weight(Weight(400));
        let mut line = |size: f32| {
            let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, size * 1.2));
            buffer.set_text(text, &attrs, Shaping::Advanced, None);
            buffer.shape_until_scroll(&mut self.fonts, false);
            let width = buffer
                .layout_runs()
                .fold(0.0_f32, |width, run| width.max(run.line_w));
            (buffer, width)
        };
        let (mut buffer, mut width) = line(size);
        if width > room {
            (buffer, width) = line(size * room / width);
        }
        let left = (middle.0 - width / 2.0).round() as i32;
        let top = (middle.1 - buffer.metrics().line_height / 2.0).round() as i32;
        let (across, down) = (to.width() as i32, to.height() as i32);
        let pixels = to.data_mut();
        let [_, r, g, b] = SUBTEXT1.to_be_bytes();
        buffer.draw(
            &mut self.fonts,
            &mut self.swash,
            Color::rgb(r, g, b),
            |x, y, w, h, color| {
                for y in (y + top).max(0)..(y + top + h as i32).min(down) {
                    for x in (x + left).max(0)..(x + left + w as i32).min(across) {
                        let at = (y * across + x) as usize * 4;
                        let alpha = u32::from(color.a());
                        for (channel, over) in [color.r(), color.g(), color.b()].iter().enumerate()
                        {
                            let under = u32::from(pixels[at + channel]);
                            let sum = u32::from(*over) * alpha + under * (255 - alpha);
                            pixels[at + channel] = (sum / 255) as u8;
                        }
                    }
                }
            },
        );
    }
}

fn paint(color: u32) -> Paint<'static> {
    let [_, r, g, b] = color.to_be_bytes();
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, 255);
    paint.anti_alias = true;
    paint
}

fn rounded([x, y, w, h]: [f32; 4], radius: f32) -> Option<Path> {
    // How far a corner's curve reaches to be round.
    let bend = radius * 0.447_715_3;
    let (right, bottom) = (x + w, y + h);
    let mut path = PathBuilder::new();
    path.move_to(x + radius, y);
    path.line_to(right - radius, y);
    path.cubic_to(right - bend, y, right, y + bend, right, y + radius);
    path.line_to(right, bottom - radius);
    path.cubic_to(
        right,
        bottom - bend,
        right - bend,
        bottom,
        right - radius,
        bottom,
    );
    path.line_to(x + radius, bottom);
    path.cubic_to(x + bend, bottom, x, bottom - bend, x, bottom - radius);
    path.line_to(x, y + radius);
    path.cubic_to(x, y + bend, x + bend, y, x + radius, y);
    path.close();
    path.finish()
}

fn padlock(to: &mut Pixmap, left: f32, middle: f32, side: f32) {
    let Some(svg) = bundled("lock").and_then(|path| std::fs::read_to_string(path).ok()) else {
        return;
    };
    let svg = svg.replace("currentColor", &format!("#{OVERLAY0:06x}"));
    let options = usvg::Options::default();
    let Ok(tree) = usvg::Tree::from_data(svg.as_bytes(), &options, &usvg::Resolvers::default())
    else {
        return;
    };
    let by = side / tree.size().width().max(tree.size().height());
    let place = Transform::from_row(by, 0.0, 0.0, by, left, middle - side / 2.0);
    resvg::render(&tree, place, &mut to.as_mut());
}

/// The whole of a screen `size` pixels big, red first.
pub fn draw(size: (u32, u32), shown: &Shown, letters: &mut Option<Letters>) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(size.0, size.1)?;
    let [_, r, g, b] = CRUST.to_be_bytes();
    for pixel in pixmap.data_mut().chunks_exact_mut(4) {
        pixel.copy_from_slice(&[r, g, b, 255]);
    }
    let ground = Ground::new((size.0 as f32, size.1 as f32));
    let k = ground.k;
    let (x, y) = (ground.size.0 / 2.0, ground.size.1 / 2.0);
    let (w, h) = (WIDTH * k, HEIGHT * k);
    let field = rounded([x - w / 2.0, y - h / 2.0, w, h], RADIUS * k)?;
    let edge = match shown.phase {
        Phase::Refused => RED,
        Phase::Checking => ACCENT,
        _ => SURFACE1,
    };
    let still = Transform::identity();
    pixmap.fill_path(&field, &paint(BASE), FillRule::Winding, still, None);
    let line = Stroke {
        width: 2.0 * k,
        ..Stroke::default()
    };
    pixmap.stroke_path(&field, &paint(edge), &line, still, None);
    padlock(&mut pixmap, x - w / 2.0 + ICON_INSET * k, y, ICON * k);
    if let Some(says) = &shown.says {
        let room = w - 2.0 * SAYS_ROOM * k;
        let written = letters.as_mut().map(|letters| {
            let write = || letters.write(&mut pixmap, says, (x, y), LETTERS * k, room);
            catch_unwind(AssertUnwindSafe(write))
        });
        if let Some(Err(_)) = written {
            warn!("the lock goes on without letters");
            *letters = None;
        }
        return Some(pixmap);
    }
    let dots = shown.dots.min(MOST_DOTS);
    for index in 0..dots {
        let along = index as f32 - (dots as f32 - 1.0) / 2.0;
        let dot = PathBuilder::from_circle(x + along * DOT_GAP * k, y, DOT * k / 2.0)?;
        pixmap.fill_path(&dot, &paint(TEXT), FillRule::Winding, still, None);
    }
    Some(pixmap)
}

#[cfg(test)]
#[path = "sketch_test.rs"]
mod tests;
