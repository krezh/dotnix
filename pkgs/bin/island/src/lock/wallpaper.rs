//! The wallpapers awww shows, as it notes them down in its cache, and hearing them change.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    time::SystemTime,
};

use futures::channel::mpsc::UnboundedSender;
use image::{
    RgbaImage,
    imageops::{self, FilterType},
};
use notify::{RecursiveMode, Watcher};
use tracing::{debug, warn};

use crate::{paths, picture, supervisor};

/// A screen a wallpaper is wanted for, and its size in pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canvas {
    pub output: String,
    pub size: (u32, u32),
}

/// A wallpaper as a screen shows it, red first.
pub struct Wallpaper {
    pub output: String,
    pub image: RgbaImage,
}

/// What awww noted down for a screen.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Note {
    path: PathBuf,
    /// Where a picture of another shape is kept in sight, as shares of what is cut away.
    gravity: (u8, u8),
    resize: Resize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Resize {
    Crop,
    Fit,
    Stretch,
    No,
}

/// In halves: 0 at the left or top, 1 in the middle, 2 at the right or bottom.
fn gravity(name: &str) -> (u8, u8) {
    let across = if name.contains("left") {
        0
    } else if name.contains("right") {
        2
    } else {
        1
    };
    let down = if name.contains("top") {
        0
    } else if name.contains("bottom") {
        2
    } else {
        1
    };
    (across, down)
}

/// Reads `namespace, how it is resized, filter, path`, each ending where the next begins at a zero.
fn parse(note: &[u8]) -> Option<Note> {
    let mut fields = note.split(|byte| *byte == 0);
    let resize = std::str::from_utf8(fields.nth(1)?).ok()?;
    let path = fields.nth(1)?;
    if path.is_empty() {
        return None;
    }
    let (kind, at) = resize.split_once(':').unwrap_or((resize, "center"));
    Some(Note {
        path: PathBuf::from(String::from_utf8_lossy(path).into_owned()),
        gravity: gravity(at),
        resize: match kind {
            "no" => Resize::No,
            "fit" => Resize::Fit,
            "stretch" => Resize::Stretch,
            _ => Resize::Crop,
        },
    })
}

/// awww's cache, where each version keeps a folder of its own.
pub fn cache() -> Option<PathBuf> {
    paths::shared_cache().map(|cache| cache.join("awww"))
}

/// The newest note any version in `cache` left for each screen, with the picture it names.
pub fn notes(cache: &Path) -> Vec<(String, Vec<u8>, PathBuf)> {
    let mut outputs: Vec<String> = fs::read_dir(cache)
        .into_iter()
        .flatten()
        .flatten()
        .flat_map(|version| fs::read_dir(version.path()).into_iter().flatten().flatten())
        .filter_map(|file| file.file_name().into_string().ok())
        .collect();
    outputs.sort();
    outputs.dedup();
    outputs
        .into_iter()
        .filter_map(|output| {
            let (_, bytes) = newest(cache, &output)?;
            let note = parse(&bytes)?;
            Some((output, bytes, note.path))
        })
        .collect()
}

/// `note` naming `path` for its picture instead.
pub fn relocated(note: &[u8], path: &Path) -> Vec<u8> {
    let mut fields: Vec<&[u8]> = note.split(|byte| *byte == 0).collect();
    let path = path.as_os_str().as_encoded_bytes();
    if let Some(field) = fields.get_mut(3) {
        *field = path;
    }
    fields.join(&0)
}

/// The newest file any version in `cache` keeps for `output`, and what it holds.
fn newest(cache: &Path, output: &str) -> Option<(PathBuf, Vec<u8>)> {
    let newest = fs::read_dir(cache)
        .ok()?
        .flatten()
        .map(|version| version.path().join(output))
        .filter_map(|path| {
            let changed = fs::metadata(&path).ok()?.modified().ok();
            Some((changed.unwrap_or(SystemTime::UNIX_EPOCH), path))
        })
        .max()?;
    let bytes = fs::read(&newest.1).ok()?;
    Some((newest.1, bytes))
}

/// The newest note any version left for `output`.
fn note(cache: &Path, output: &str) -> Option<Note> {
    parse(&newest(cache, output)?.1)
}

/// `image` as awww lays it out on a screen `size` big.
fn framed(image: RgbaImage, size: (u32, u32), note: &Note) -> RgbaImage {
    let (width, height) = size;
    let (from_w, from_h) = image.dimensions();
    let ratios = (width as f32 / from_w as f32, height as f32 / from_h as f32);
    let resized = |w: u32, h: u32| {
        if (w, h) == (from_w, from_h) {
            image
        } else if w * 2 <= from_w && h * 2 <= from_h {
            imageops::thumbnail(&image, w, h)
        } else {
            imageops::resize(&image, w, h, FilterType::Triangle)
        }
    };
    let ratio = match note.resize {
        Resize::Stretch => return resized(width, height),
        Resize::Crop => ratios.0.max(ratios.1),
        Resize::Fit => ratios.0.min(ratios.1),
        Resize::No => 1.0,
    };
    let scaled = resized(
        ((from_w as f32 * ratio).round() as u32).max(1),
        ((from_h as f32 * ratio).round() as u32).max(1),
    );
    if scaled.dimensions() == size {
        return scaled;
    }
    let mut out = RgbaImage::from_pixel(width, height, image::Rgba([0, 0, 0, 255]));
    let shift = |room: u32, side: u32, share: u8| {
        (i64::from(room) - i64::from(side)) * i64::from(share) / 2
    };
    imageops::replace(
        &mut out,
        &scaled,
        shift(width, scaled.width(), note.gravity.0),
        shift(height, scaled.height(), note.gravity.1),
    );
    out
}

/// What wakes the worker.
enum Word {
    /// These are the screens now.
    Screens(Vec<Canvas>),
    /// Something in the cache changed.
    Changed,
}

/// Reads wallpapers off whatever shows them.
pub struct Wallpapers {
    words: mpsc::Sender<Word>,
}

impl Wallpapers {
    /// Sends each screen's wallpaper, then every one awww changes to, as noted down in `notes`
    /// or else in awww's own cache.
    pub fn follow(notes: Option<PathBuf>, sender: UnboundedSender<Wallpaper>) -> Self {
        let (words, heard) = mpsc::channel();
        let changed = words.clone();
        supervisor::spawn("island-wallpaper", move || {
            if let Some(cache) = source(notes, cache) {
                run(&cache, &heard, changed, &sender);
            }
        });
        Self { words }
    }

    pub fn screens(&self, screens: Vec<Canvas>) {
        let _ = self.words.send(Word::Screens(screens));
    }
}

/// `notes` where that folder is there, else `fallback`.
fn source(notes: Option<PathBuf>, fallback: impl FnOnce() -> Option<PathBuf>) -> Option<PathBuf> {
    notes.filter(|notes| notes.is_dir()).or_else(fallback)
}

/// Reads and lays out every screen's wallpaper, each on a thread of its own.
fn load(wanted: Vec<(Canvas, Note)>, sender: &UnboundedSender<Wallpaper>) {
    for (canvas, note) in wanted {
        let sender = sender.clone();
        supervisor::spawn("island-wallpaper-read", move || {
            let Some(image) = picture::decode(&note.path) else {
                warn!(path = %note.path.display(), "cannot read the wallpaper");
                return;
            };
            debug!(output = canvas.output, path = %note.path.display(), "wallpaper read");
            let image = framed(image, canvas.size, &note);
            let _ = sender.unbounded_send(Wallpaper {
                output: canvas.output,
                image,
            });
        });
    }
}

fn run(
    cache: &Path,
    heard: &mpsc::Receiver<Word>,
    changed: mpsc::Sender<Word>,
    sender: &UnboundedSender<Wallpaper>,
) {
    let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if event.is_ok_and(|event| event.kind.is_create() || event.kind.is_modify()) {
            let _ = changed.send(Word::Changed);
        }
    });
    let _watching = match watcher {
        Ok(mut watcher) => match watcher.watch(cache, RecursiveMode::Recursive) {
            Ok(()) => Some(watcher),
            Err(error) => {
                warn!("cannot hear awww change the wallpaper: {error}");
                None
            }
        },
        Err(error) => {
            warn!("cannot watch awww's cache: {error}");
            None
        }
    };
    let mut screens: Vec<Canvas> = Vec::new();
    let mut shown: Vec<(Canvas, Note)> = Vec::new();
    for word in heard {
        if let Word::Screens(now) = word {
            screens = now;
            shown.retain(|(canvas, _)| screens.contains(canvas));
        }
        let mut wanted = Vec::new();
        for canvas in &screens {
            // One awww never showed anything on borrows another's.
            let others = screens.iter().map(|other| &other.output);
            let found = [&canvas.output]
                .into_iter()
                .chain(others)
                .find_map(|output| note(cache, output));
            let Some(note) = found else {
                continue;
            };
            let entry = (canvas.clone(), note);
            if shown.contains(&entry) {
                continue;
            }
            shown.retain(|(other, _)| other != canvas);
            shown.push(entry.clone());
            wanted.push(entry);
        }
        load(wanted, sender);
    }
}

#[cfg(test)]
#[path = "wallpaper_test.rs"]
mod tests;
