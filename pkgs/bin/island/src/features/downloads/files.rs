//! What a downloaded file is, and opening, showing and removing it.

use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use tracing::{debug, warn};
use zbus::block_on;

use crate::{
    dbus,
    launch::{self, Launch},
    supervisor,
    theme::{MAUVE, PEACH, SKY, YELLOW},
    uri,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Disc,
    Archive,
    Film,
    Other,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Disc, Kind::Archive, Kind::Film, Kind::Other];

    pub fn of(name: &str) -> Self {
        let ending = Path::new(name)
            .extension()
            .map(|ending| ending.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        match ending.as_str() {
            "iso" | "img" | "qcow2" | "vmdk" | "dmg" => Kind::Disc,
            "zip" | "tar" | "gz" | "tgz" | "xz" | "txz" | "zst" | "bz2" | "7z" | "rar" | "lz4"
            | "deb" | "rpm" | "jar" => Kind::Archive,
            "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" | "mpg" | "mpeg" | "ts" => Kind::Film,
            _ => Kind::Other,
        }
    }

    /// Of island's own icons.
    pub const fn icon(self) -> &'static str {
        match self {
            Kind::Disc => "disc",
            Kind::Archive => "archive",
            Kind::Film => "film",
            Kind::Other => "file-text",
        }
    }

    pub const fn glyph(self) -> &'static str {
        match self {
            Kind::Disc => "download-disc",
            Kind::Archive => "download-archive",
            Kind::Film => "download-film",
            Kind::Other => "download-file",
        }
    }

    pub const fn color(self) -> u32 {
        match self {
            Kind::Disc => SKY,
            Kind::Archive => YELLOW,
            Kind::Film => MAUVE,
            Kind::Other => PEACH,
        }
    }
}

/// The name a link's file will likely have, until the engine says; its server's without one.
pub fn name_in(link: &str) -> String {
    let rest = link.split_once("://").map_or(link, |(_, rest)| rest);
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let last = path.rsplit('/').find(|part| !part.is_empty());
    let name = last.map_or_else(
        // Before an `@` may be a password.
        || host.rsplit('@').next().unwrap_or_default().to_owned(),
        |last| uri::unescape(last).unwrap_or_else(|| last.to_owned()),
    );
    shown(&name)
}

/// A server chooses the name, so what could move the text around it is left out.
pub fn shown(name: &str) -> String {
    let odd = |c: char| {
        c.is_control()
            || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    name.chars().filter(|c| !odd(*c)).collect()
}

/// Tells the file the engine made from one put there in its place since.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Left {
    device: u64,
    inode: u64,
}

impl Left {
    pub fn at(path: &Path) -> Option<Self> {
        let found = fs::symlink_metadata(path).ok()?;
        found.is_file().then(|| Self {
            device: found.dev(),
            inode: found.ino(),
        })
    }
}

pub fn size(path: &Path) -> Option<u64> {
    fs::metadata(path).ok().map(|found| found.len())
}

/// Removes an unfinished file, only ever a plain file right inside `dir`, where the engine writes.
pub fn discard(path: &Path, dir: &Path) {
    if path.parent() != Some(dir) || Left::at(path).is_none() {
        debug!(path = %path.display(), "not removing what is not an unfinished download");
        return;
    }
    if let Err(error) = fs::remove_file(path) {
        warn!(path = %path.display(), "cannot remove the unfinished download: {error}");
    }
}

fn xdg_open(path: &Path) {
    launch::spawn(Launch {
        id: "xdg-open".to_owned(),
        name: "Downloaded file".to_owned(),
        argv: vec!["xdg-open".to_owned(), path.to_string_lossy().into_owned()],
        directory: None,
    });
}

pub fn open(path: &Path) {
    xdg_open(path);
}

const FILE_MANAGER: &str = "org.freedesktop.FileManager1";

/// In the file manager with the file picked; only its folder where none can pick one.
pub fn show(path: PathBuf) {
    supervisor::spawn("island-show-file", move || {
        let asked = block_on(async {
            dbus::session_with_timeout()
                .await?
                .call_method(
                    Some(FILE_MANAGER),
                    "/org/freedesktop/FileManager1",
                    Some(FILE_MANAGER),
                    "ShowItems",
                    &(vec![uri::of_path(&path)], ""),
                )
                .await
        });
        if let Err(error) = asked {
            debug!("no file manager shows files, opening the folder: {error}");
            if let Some(folder) = path.parent() {
                xdg_open(folder);
            }
        }
    });
}

#[cfg(test)]
#[path = "files_test.rs"]
mod tests;
