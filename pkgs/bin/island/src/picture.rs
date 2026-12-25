use std::{
    collections::HashMap,
    fmt,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::SystemTime,
};

use image::{
    RgbaImage,
    imageops::{self, FilterType},
};
use resvg::{tiny_skia, usvg};

use crate::{icons, share::Image, sync::lock, theme};

#[derive(Clone)]
pub enum Picture {
    File(PathBuf),
    /// Blue first.
    Pixels(Arc<RgbaImage>),
    /// Pixels that keep changing, such as a window shown live.
    Live(Arc<Live>),
}

/// What a live picture shows now: an image on the GPU, made by whatever draws it through
/// [`share`](crate::share) and scaled as it is drawn.
#[derive(Clone)]
pub struct Frame {
    pub image: Image,
    pub size: (u32, u32),
    /// Its alpha is to be ignored.
    pub opaque: bool,
}

/// A picture whose pixels its owner replaces as they change: whatever shows it keeps one place
/// for it and redraws only that place, without anything else being laid out again.
pub struct Live {
    frame: Mutex<Frame>,
    version: AtomicU64,
}

impl Live {
    pub fn new(frame: Frame) -> Arc<Self> {
        Arc::new(Self {
            frame: Mutex::new(frame),
            version: AtomicU64::new(0),
        })
    }

    pub fn show(&self, frame: Frame) {
        *lock(&self.frame) = frame;
        self.version.fetch_add(1, Ordering::Release);
    }

    pub fn frame(&self) -> Frame {
        lock(&self.frame).clone()
    }

    /// Counts the images shown.
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }
}

impl Picture {
    pub fn pixels(buffer: RgbaImage) -> Self {
        Self::Pixels(Arc::new(buffer))
    }

    /// The picture in the file at `path`, read now rather than as it is first drawn, so a worker
    /// can take that off whatever draws it.
    pub fn read(path: &Path) -> Option<Self> {
        let mut image = decode(path)?;
        swap_red_blue(&mut image);
        Some(Self::pixels(image))
    }
}

/// Turns pixels blue first from red first, or back.
pub fn swap_red_blue(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
}

/// Its longer side made `size`. Filtering runs on premultiplied color, so transparent pixels do not
/// bleed a dark fringe into the edges.
pub fn fitted(mut buffer: RgbaImage, size: u32) -> RgbaImage {
    let (width, height) = buffer.dimensions();
    let longer = u64::from(width.max(height));
    if longer == u64::from(size) {
        return buffer;
    }
    let fit = |side: u32| {
        let fitted = (u64::from(side) * u64::from(size)).div_ceil(longer).max(1);
        u32::try_from(fitted).unwrap_or(size)
    };
    for pixel in buffer.pixels_mut() {
        let alpha = u16::from(pixel.0[3]);
        for channel in &mut pixel.0[..3] {
            *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
    buffer = imageops::resize(&buffer, fit(width), fit(height), FilterType::Lanczos3);
    for pixel in buffer.pixels_mut() {
        let alpha = u16::from(pixel.0[3]);
        for channel in &mut pixel.0[..3] {
            if let Some(straight) = (u16::from(*channel) * 255 + alpha / 2).checked_div(alpha) {
                *channel = straight.min(255) as u8;
            }
        }
    }
    buffer
}

/// SVGs are drawn at twice their own size, so they stay sharp shown larger.
const SVG_DETAIL: f32 = 2.0;
const MOST_SVG: f32 = 4096.0;

pub fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    if path.starts_with("/nix/store") {
        return None;
    }
    let found = std::fs::metadata(path).ok()?;
    Some((found.modified().ok()?, found.len()))
}

/// The picture in the file at `path`, red first.
pub fn decode(path: &Path) -> Option<RgbaImage> {
    if !icons::is_svg(path) {
        return image::ImageReader::open(path)
            .ok()?
            .with_guessed_format()
            .ok()?
            .decode()
            .ok()
            .map(|image| image.into_rgba8());
    }
    let tree = usvg::Tree::from_data(
        &std::fs::read(path).ok()?,
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    )
    .ok()?;
    let size = tree.size();
    let detail = SVG_DETAIL.min(MOST_SVG / size.width().max(size.height()));
    let (width, height) = (size.width() * detail, size.height() * detail);
    let mut pixmap = tiny_skia::Pixmap::new((width as u32).max(1), (height as u32).max(1))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(detail, detail),
        &mut pixmap.as_mut(),
    );
    let (width, height) = (pixmap.width(), pixmap.height());
    let mut rgba = pixmap.take();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        if pixel[3] > 0 {
            let alpha = f32::from(pixel[3]) / 255.0;
            for channel in &mut pixel[..3] {
                *channel = (f32::from(*channel) / alpha) as u8;
            }
        }
    }
    RgbaImage::from_raw(width, height, rgba)
}

/// Pixels looked at along each side when finding a picture's color.
const SAMPLES: u32 = 64;
/// Grey and dark pixels say little about a picture's color.
const VIVID: f32 = 0.25;
const BRIGHT: f32 = 0.2;
/// Below this share of vivid pixels a picture has no color of its own.
const COLORFUL: f32 = 0.02;

/// The palette's color a picture shows most of, counting its vivid pixels by how vivid they are;
/// `None` for one mostly grey.
pub fn main_color(image: &RgbaImage) -> Option<u32> {
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 {
        return None;
    }
    let mut votes: Vec<(u32, f32)> = Vec::new();
    let mut total = 0.0;
    for row in 0..SAMPLES {
        for column in 0..SAMPLES {
            let pixel = image.get_pixel(column * width / SAMPLES, row * height / SAMPLES);
            if pixel[3] < 128 {
                continue;
            }
            let rgb = u32::from(pixel[0]) << 16 | u32::from(pixel[1]) << 8 | u32::from(pixel[2]);
            let (_, saturation, value) = theme::hsv(rgb);
            if saturation < VIVID || value < BRIGHT {
                continue;
            }
            let weight = saturation * value;
            total += weight;
            let accent = theme::nearest_accent(rgb);
            match votes.iter_mut().find(|(color, _)| *color == accent) {
                Some((_, count)) => *count += weight,
                None => votes.push((accent, weight)),
            }
        }
    }
    if total < COLORFUL * (SAMPLES * SAMPLES) as f32 {
        return None;
    }
    votes
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(color, _)| color)
}

/// How many files' colors are kept.
const KEPT_COLORS: usize = 400;

/// The main color of the picture in the file at `path`, worked out once for each.
pub fn file_color(path: &Path) -> Option<u32> {
    type Seen = (PathBuf, Option<(SystemTime, u64)>);
    static KNOWN: Mutex<Option<HashMap<Seen, Option<u32>>>> = Mutex::new(None);
    let seen = (path.to_owned(), stamp(path));
    if let Some(known) = lock(&KNOWN).get_or_insert_default().get(&seen) {
        return *known;
    }
    let color = decode(path).as_ref().and_then(main_color);
    let mut known = lock(&KNOWN);
    let known = known.get_or_insert_default();
    if known.len() >= KEPT_COLORS {
        known.clear();
    }
    known.insert(seen, color);
    color
}

/// Pixel images compare by identity: decoding them again makes a new image, even when the pixels
/// are the same.
impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Picture::File(left), Picture::File(right)) => left == right,
            (Picture::Pixels(left), Picture::Pixels(right)) => Arc::ptr_eq(left, right),
            (Picture::Live(left), Picture::Live(right)) => Arc::ptr_eq(left, right),
            _ => false,
        }
    }
}

impl fmt::Debug for Picture {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Picture::File(path) => formatter.debug_tuple("File").field(path).finish(),
            Picture::Pixels(image) => formatter
                .debug_tuple("Pixels")
                .field(&Arc::as_ptr(image))
                .finish(),
            Picture::Live(live) => formatter
                .debug_tuple("Live")
                .field(&Arc::as_ptr(live))
                .finish(),
        }
    }
}
